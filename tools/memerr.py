"""Bounded public allocator probes derived from Lua 5.5.1 memerr.lua.

Build release c-api first. Run
python3 tools/memerr.py "$LUA_SRC" "$LUA_TESTS" [--csv target/memerr.csv] [--dense-bytes] [case ...]
These are callbacks, public C equivalents and separate recovery probes. They
do not run the entire script, provide T, or claim layout/count equivalence.

Each trial has a fresh state and a no-fault replay on that state. The C host
limits tracked live data to 8 MiB and 512 blocks, and enumerates up to 256
changed-size allocations. It denies one request or all requests after a
fixed allowance. The default checks seven fixed headrooms. --dense-bytes
also checks every byte budget from 0 through 2304, retaining both larger
samples. The tighter sweep can expose non-monotone failures between them.
The reclaim trial starts with 64 KiB of collectible userdata and no headroom.
The supervisor applies official_api's 8 CPU seconds, 256 MiB address space
and zero file/core limits per host and case, plus a 12 second timeout.

The private panic, overflow, forced stack and finalizer-manipulation
branches are excluded. File probes use stdout formatting, a private seekable
stdin fixture and paths under /dev/null. An external string observes reclamation and a separate
userdata checks finalizer deferral. DIFF exits nonzero. OK means the sampled
outcomes satisfied the checks, not that request sizes or thresholds coincide.
"""
import argparse
import csv
from dataclasses import dataclass
import json
from pathlib import Path
import subprocess
import tempfile

from official_api import ROOT, TARGET, limits, reviewed

SHA = "02cc2a754e688bdfcbf507e009d899c4d367f27ced45094b68fdf208a6912491"

# Start, end and optional dependencies for the original Lua function
# expressions passed to testamem. The test runner replaces the outer
# unbounded search, not the callback or the assertions inside it.
CALLBACKS = {
    "call": (107, 107, 0),
    "empty": (116, 118, 0),
    "concat": (120, 122, 0),
    "thread": (124, 126, 0),
    "vararg": (130, 132, 129),
    "opt": (136, 137, 135),
    "tbc": (142, 151, 0),
    "load": (189, 191, 0),
    "gsub": (218, 221, 0),
    "dump": (223, 228, 194),
    "mixed": (241, 245, 0),
    "ctor": (247, 250, 0),
    "closure": (254, 259, 252),
    "wrap": (261, 268, 0),
    "buffer": (273, 275, 271),
    "stack": (278, 283, 0),
}
EQUIVALENTS = {"state": "110-114", "worker": "174-176"}
EXTRA = {
    "baseopen": "",
    "pkgopen": "",
    "pkgexpand": "",
    "dbchild": ("local co=coroutine.create(function() local x={} coroutine.yield(x) return x end) "
                "local ok,item=coroutine.resume(co) return function() "
                "local n,v=debug.getlocal(co,1,1) return ok and n=='x' and item==v end"),
    "namedbad": ("local t=setmetatable({},{__name='Widget'}) "
                 "return function() string.len(t) end"),

    "coopen": "",
    "stropen": "",
    "tabopen": "",
    "utfopen": "",
    "dbopen": "",
    "mathopen": "",

    "osdate": "return function() return #os.date('!%Y-%m-%d',0)==10 end",
    "oslong": ("local fmt='!'..string.rep('%Y',100) "
               "return function() return #os.date(fmt,0)==400 end"),
    # Lua reserves 250 bytes for a conversion before checking its format.
    "osinline": ("local fmt='!'..string.rep('a',774)..'%Y' "
                 "return function() return #os.date(fmt,0)==778 end"),
    "osbox": ("local fmt='!'..string.rep('a',775)..'%Y' "
              "return function() return #os.date(fmt,0)==779 end"),
    "osgrow": ("local fmt='!'..string.rep('%Y',1024) "
               "return function() return #os.date(fmt,0)==4096 end"),
    "osbadfmt": ("local fmt='!'..string.rep('a',775)..'%?' "
                 "return function() os.date(fmt,0) end"),
    "ostable": ("return function() local t=os.date('!*t',0) "
                "return t.year==1970 and t.month==1 and t.day==1 and t.isdst==false end"),
    "ostime": ("return function() local t={year=2020,month=2,day=29} "
               "return os.time(t)~=nil and t.yday==60 end"),
    "osnum": "return function() return #os.date(123456789,0)==9 end",
    "osbad": "local t=setmetatable({},{}) return function() os.difftime(t,0) end",
    "auxbad": "local t=setmetatable({},{}) return function() string.len(t) end",
    "ioopen": "",
    "dblocal": ("return function() local item=42 local n,v=debug.getlocal(1,1) "
                "return #n==4 and v==42 end"),
    "dbtemp": "return function() local n=debug.getlocal(0,1) return #n>0 end",
    "dbup": ("local item=42 local function f() return item end return function() "
             "local n,v=debug.getupvalue(f,1) return #n==4 and v==42 end"),
    "pkgnum": "return function() local f,e=package.searchpath(123456789,'/dev/null/?') return not f and #e>20 end",
    "iodefault": "return function() return io.input()==io.stdin and io.output()==io.stdout end",
    "osopen": "",

    "pathlong": ("local name=string.rep('a',200) return function() "
                 "local f,e=package.searchpath(name,'/dev/null/?;/dev/null/?.lua') "
                 "return f==nil and #e>400 end"),
    "iolong": ("return function() local f=io.stdin f:seek('set',0) "
               "local a,b=f:read('l',1) return #a==4097 and b=='Y' and f:seek()==4099 end"),
    "pathmiss": ("return function() local f,e=package.searchpath('a.b','/dev/null/?.lua') "
                 "return f==nil and #e==27 and e:sub(10,26)=='/dev/null/a/b.lua' end"),
    "pathhit": "return function() return package.searchpath('null','/dev/?')=='/dev/null' end",
    # Prefix before and after each fragment matters: 1020 bytes stay
    # inline, 1021 grows while adding the suffix, 1023 while copying.
    **{label: (f"local msg=string.rep('x',{size}) "
               "local function loader(name,d) return name=='hit' and d==17 end "
               "local function first() return msg end "
               "local function last() return loader,17 end "
               "package.searchers={first,last} package.loaded.hit=false "
               "return function() package.loaded.hit=false "
               "local value,data=require('hit') return value and data==17 end")
       for label, size in (("reqinline", 1020), ("reqprefix", 1021), ("reqbox", 1023))},
    "reqgrow": ("local msg=string.rep('x',800) local function part() return msg end "
                "local function load() return true end "
                "package.searchers={part,part,part,function() return load end} "
                "package.loaded.hit=false return function() package.loaded.hit=false "
                "return require('hit') end"),
    "reqmiss": ("local msg=string.rep('x',1025) "
                "package.searchers={function() return msg end} "
                "return function() return require('absent') end"),
    "premiss": "return function() return #package.searchers[1]('missing')>20 end",
    "prehit": ("local f=function() end package.preload.x=f return function() "
               "local g,s=package.searchers[1]('x') return g==f and #s==9 end"),
    "iobytes": ("return function() local f=io.stdin f:seek('set',0) "
                "local a,b=f:read(80,1) return #a==80 and b=='X' and f:seek()==81 end"),
    "ioline": ("return function() local f=io.stdin f:seek('set',0) "
               "local a,b=f:read('l',1) return #a==81 and b=='Y' and f:seek()==83 end"),
    "ioall": ("return function() local f=io.stdin f:seek('set',0) "
              "local a=f:read('a') return #a==83 and f:seek()==83 end"),
    "hookset": ("local co=coroutine.create(function() end) local f=function() end "
                "return function() debug.sethook(co,f,'cr',10) "
                "local h,m,n=debug.gethook(co) return h==f and #m==2 and n==10 end"),
    "hookcall": ("local function f() return 42 end return function() local calls=0 "
                 "debug.sethook(function(e) calls=calls+1 end,'c') "
                 "local x=f() debug.sethook() return calls==2 and x==42 end"),

    "dbinfo": "return function() return debug.getinfo(1,'u').nparams==0 end",
    "dblines": ("local co=coroutine.create(function() end) local function f() end "
                "return function() local t=debug.getinfo(co,f,'L') "
                "return t.func==nil and t.activelines[1] end"),
    "dbfull": ("local function f(x) return x end return function() local t=debug.getinfo(f,'SufL') "
               "return t.func==f and t.nparams==1 and t.activelines[1] and #t.source>0 end"),
    "dbmask": ("local co=coroutine.create(function() end) local f=function() end "
               "debug.sethook(co,f,'rlc',123) return function() local h,m,n=debug.gethook(co) "
               "return h==f and #m==3 and n==123 end"),
    "dbtext": "return function() return #debug.traceback(123456789)>0 end",
    "iotext": "return function() return #tostring(io.stdout)>0 end",
    "mathint": "return function() return #math.type(11)==7 end",
    "mathfloat": "return function() return #math.type(1.5)==5 end",
    "fileerr": ("return function() local f,e=loadfile('/dev/null/rs-lua.lua') "
                "return f==nil and #e>20 end"),
    "costate": "return function() return #coroutine.status(coroutine.create(function() end)) == 9 end",
    "fmtmt": "return function() local t=setmetatable({},{}) return #string.format('%s',t)>0 end",
    "pairsmt": "return function() local t=setmetatable({},{}) local f,x=pairs(t) return x==t end",
    "pairscustom": "return function() local t=setmetatable({},{__pairs=function(x) return next,x end}) local f,x=pairs(t) return x==t end",
    "strmt": "return function() local t=setmetatable({},{}) return #tostring(t)>0 end",
    "strplain": "return function() return #tostring({})>0 end",
    "protected": "return function() local t=setmetatable({},{}) return getmetatable(t)~=nil end",
    "strnil": "return function() return #tostring(nil)==3 end",
    "strfalse": "return function() return #tostring(false)==5 end",
    "strbool": "return function() return #tostring(true)==4 end",
    "typebool": "return function() return #type(true)==7 end",
    "typetab": "return function() return #type({})==5 end",
    "strnum": "return function() return #tostring(123456789)>0 end",
    "strfloat": "return function() return #tostring(1234.56789)>0 end",
    "rehash": ("return function() local t={} for i=1,48 do t[-i]=i end "
               "for i=1,48 do if t[-i]~=i then return false end end return true end"),
    "capture": ("return function() local t={} for i=1,12 do local x={i} "
                "t[i]=function() return x[1] end end return t[1]()==1 and t[12]()==12 end"),
    "weakkey": ("return function() local t=setmetatable({}, {__mode='k'}) "
                "local k={} t[k]={k} return getmetatable(t).__mode=='k' "
                "and t[k][1]==k end"),
    "suspended": ("return function() local co=coroutine.create(function() "
                  "local t={42} coroutine.yield(t) return t end) "
                  "local ok,t=coroutine.resume(co) if not ok then error(t) end "
                  "local done,v=coroutine.resume(co) "
                  "if not done then error(v) end return t==v and v[1]==42 end"),
    "unpacked": ("return function() local t={[513]=42} local a=table.pack(table.unpack(t,1,513)) "
                 "return a.n==513 and a[513]==42 and a[1]==nil end"),
    "pack": "return function() return table.pack(10,20,30) end",
    "repedge": "return function() return #string.rep('ab',512)==1024 end",
    "repbox": "return function() return #string.rep('a',1025)==1025 end",
    "repsep": ("return function() local s=string.rep('a',513,'b') "
               "return #s==1025 and s:byte(1024)==98 end"),
    "reverse": ("local input=string.rep('a',512)..'b'..string.rep('c',512) "
                "return function() local s=string.reverse(input) "
                "return #s==1025 and s:byte(1)==99 and s:byte(1025)==97 end"),
    "lower": ("local input=string.rep('A',1024)..'B' return function() "
              "local s=string.lower(input) return #s==1025 and s:byte(1025)==98 end"),
    "upper": ("local input=string.rep('x',1024) return function() "
              "local s=string.upper(input) return #s==1024 and s:byte(1024)==88 end"),
    "rep": "return function() return string.rep('a',300) end",
    "runtime": "return function() local f=nil; return f() end",
    "close": "return function(obj) local x <close> = obj; return {} end",
    "replace": "return function(obj) local x <close> = obj; return {} end",
    "parse": "",   # direct luaL_loadbufferx with the malformed text 'x='
    "reader": ("local i = 0; local function read() i = i+1; "
               "if i == 1 then return 'return ' elseif i == 2 then return '"
               + " " * 300 + "42' elseif i == 3 then return nil end; error('past EOF') end; "
               "return function() i = 0; local f,e = load(read, '@reader', 't'); "
               "if f then assert(i == 3) end; return f,e end"),
}


def generate(work, tests):
    lines = reviewed(tests / "memerr.lua", SHA)
    inputs = {}
    for name, (first, last, dep) in CALLBACKS.items():
        prefix = "".join(lines[dep:201 if name == "dump" else first]) if dep else ""
        body = "".join(lines[first:last + 1]).strip()
        # Drop only the outer testamem(name, ...) and any local assignment.
        expr = body[body.index("function", body.index(",") + 1):-1]
        if not expr.endswith("end") or not body.endswith(")"):
            raise ValueError(f"bad callback at line {first}")
        inputs[name] = prefix + "return " + expr
    inputs.update(dict.fromkeys(EQUIVALENTS, ""))
    inputs.update(EXTRA)
    with (work / "memerr.inc").open("w") as f:
        f.write("static const Case cases[] = {\n")
        for name, code in inputs.items():
            f.write(f'  {{{name.upper()}, "{name}", {json.dumps(code)}}},\n')
        f.write("};\n")


def build(work, name, include, library):
    host = work / name
    subprocess.run(["cc", "-std=c11", "-Wall", "-Wextra", "-Werror", "-O2",
                    "-fno-strict-aliasing", "-I", work, "-I", include,
                    ROOT / "tests/c/memerr.c", library, "-ldl", "-lm", "-lpthread",
                    "-o", host], check=True)
    return host


@dataclass(frozen=True)
class Row:
    mode: str
    at: int
    calls: int
    denied: int
    old_or_tag: int
    size: int
    swept: int
    status: str
    retry: str


def run(host, name, dense=False):
    with tempfile.TemporaryDirectory(dir=TARGET) as cwd, tempfile.TemporaryFile() as stream:
        if name == "iolong":
            stream.write(b"a" * 4096 + b"X\nY")
            stream.seek(0)
        elif name in {"iobytes", "ioline", "ioall"}:
            stream.write(b"a" * 80 + b"X\nY")
            stream.seek(0)
        command = [host, name]
        if dense:
            command.append("--dense-bytes")
        p = subprocess.run(command, stdin=stream, cwd=cwd,
                           env={"LC_ALL": "C", "LUA_PATH": "", "LUA_CPATH": "",
                                "LUA_PATH_5_5": "first;;last" if name == "pkgexpand" else "",
                                "LUA_CPATH_5_5": ""},
                           capture_output=True, text=True, preexec_fn=limits, timeout=12)
    if p.returncode or p.stderr:
        raise ValueError(f"{host.name} exit {p.returncode}, {p.stderr.strip()} "
                         f"after {p.stdout.splitlines()[-1:]}")
    rows = []
    for t in csv.reader(p.stdout.splitlines()):
        mode, *counts, status, retry = t
        rows.append(Row(mode, *map(int, counts), status, retry))
    return rows


def validate(name, rows, dense=False):
    if not rows or rows[0].mode != "normal" or rows[0].status != "ok":
        raise ValueError("missing or incorrect no-fault control")
    n = rows[0].calls
    if name in {"strnil", "strfalse", "strbool"} and n != 0:
        raise ValueError(f"reserved literal formatting allocated {n} times")
    by_mode = {m: [r for r in rows if r.mode == m]
               for m in ("normal", "once", "count", "bytes", "reclaim")}
    budgets = list(range(2305)) if dense else [0, 7, 64, 256, 1024]
    budgets.extend((4096, 16384))
    if (len(rows) != 2 * n + 3 + len(budgets) or len(by_mode["normal"]) != 1
            or len(by_mode["reclaim"]) != 1 or [r.at for r in by_mode["bytes"]] != budgets
            or [r.at for r in by_mode["once"]] != list(range(1, n + 1))
            or [r.at for r in by_mode["count"]] != list(range(n + 1))):
        raise ValueError("incomplete allocation sweep")
    for r in rows:
        rethrown = (name == "suspended" and r.mode == "bytes" and r.denied >= 2
                    and r.swept and r.status == "rethrow")
        partial = (name == "reqmiss" and r.mode == "bytes" and r.denied >= 2
                   and r.swept and r.status == "partial")
        if (r.retry != "ok" or (not rethrown and not partial and r.status not in {"ok", "oom", "caught", "replaced"})
                or (not r.denied and (r.status != "ok" or r.swept))
                or (r.mode == "once" and r.denied != 1)):
            raise ValueError(f"unexpected outcome {r}")
    if name == "reqmiss" and dense and not any(r.status == "partial" for r in rows):
        raise ValueError("missing failure while formatting the module diagnostic")
    # memerr.lua:108,133,138. Keep the three-allocation check explicitly
    # separate from the general rule that allocator profiles can differ.
    first = next((r.at for r in by_mode["count"] if r.status == "ok"), None)
    expected = {"call": 0, "opt": 0, "vararg": 3}
    if first is None or (name in expected and first != expected[name]):
        raise ValueError(f"unexpected count threshold {first} for {name}")
    return by_mode


def compare(c, rs):
    # Within a callback, compare recovery semantics, never the Nth C request
    # with the Nth Rust request. Lua itself does not retry some allocations,
    # e.g. the direct allocator used for luaL_Buffer or an unfinished state.
    def behavior(r):
        return r.status, r.swept

    differences = []
    ref, actual = c["reclaim"][0], rs["reclaim"][0]
    if ref.status != actual.status or (ref.denied and actual.denied and ref.swept != actual.swept):
        differences.append(f"reclaim {ref.status}/{actual.status}")
    allowed = {behavior(r) for r in c["once"]}
    unexpected = [r for r in rs["once"] if behavior(r) not in allowed]
    if unexpected:
        differences.append(f"{len(unexpected)} unexpected single faults, first #{unexpected[0].at}")
    # Only require an observed emergency collection for callbacks where
    # *every* injected reference fault, across all modes, triggered one.
    denied = [r for rows in c.values() for r in rows if r.denied]
    for mode in ("count", "bytes"):
        missing = [r for r in rs[mode] if r.denied and not r.swept]
        if denied and all(r.swept for r in denied) and missing:
            differences.append(f"{mode} no sweep at {missing[0].at}")
    return differences


def label(name):
    if name in CALLBACKS:
        start, end, _ = CALLBACKS[name]
        lines = str(start) if start == end else f"{start}-{end}"
        return f"memerr.lua:{lines} callback"
    if name in EQUIVALENTS:
        return f"memerr.lua:{EQUIVALENTS[name]} equivalent"
    return "additional probe"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("src", type=Path, help="Lua 5.5.1 src with liblua.a")
    parser.add_argument("tests", type=Path, help="Lua 5.5.1 test distribution")
    parser.add_argument("--csv", type=Path, help="write individual observations")
    parser.add_argument("--dense-bytes", action="store_true",
                        help="also test every spare-byte budget from 0 through 2304")
    parser.add_argument("cases", nargs="*")
    args = parser.parse_intermixed_args()
    names = list(CALLBACKS) + list(EQUIVALENTS) + list(EXTRA)
    if set(args.cases) - set(names) or len(set(args.cases)) != len(args.cases):
        parser.error("choose each case at most once from " + ", ".join(names))
    names = args.cases or names
    TARGET.mkdir(exist_ok=True)
    failures = 0
    records = []
    different = 0
    compared = 0
    with tempfile.TemporaryDirectory(dir=TARGET) as tmp:
        work = Path(tmp)
        generate(work, args.tests)
        c = build(work, "C", args.src, args.src / "liblua.a")
        rs = build(work, "Rust", ROOT / "src/c_api/include", TARGET / "release/librs_lua.a")
        print("Single denials recovered / injected, C then Rust. "
              "Each process has its own allocation profile.")
        for name in names:
            title = f"{label(name)} [{name}]"
            data = []
            for host in (c, rs):
                try:
                    rows = run(host, name, args.dense_bytes)
                    records.extend((name, host.name, *vars(r).values()) for r in rows)
                    data.append(validate(name, rows, args.dense_bytes))
                except (ValueError, OSError, subprocess.SubprocessError) as e:
                    print(f"{title} FAIL {host.name} {e}")
            if len(data) < 2:
                failures += 1
                continue
            diff = compare(*data)
            failures += bool(diff)
            summary = "  ".join(f"{sum(r.status == 'ok' for r in d['once'])}/{len(d['once'])}"
                                if d["once"] else "none" for d in data)
            print(f"{title} {summary}  " + ("DIFF " + ", ".join(diff) if diff else "OK"))
            if args.dense_bytes:
                # A valid OOM on only one engine is an observable threshold
                # difference, even when each recovers correctly in isolation.
                ref, actual = (d["bytes"][:2305] for d in data)
                mismatches = sum(x.status != y.status for x, y in zip(ref, actual, strict=True))
                for engine, rows in (("C", ref), ("Rust", actual)):
                    rethrows = [r.at for r in rows if r.status == "rethrow"]
                    if rethrows:
                        print(f"  {name} {engine} rethrew the child error with a prefix at "
                              f"{len(rethrows)} budget(s), first at {rethrows[0]} bytes")
                compared += len(ref)
                different += mismatches
                if mismatches:
                    first = [next((r.at for r in group if r.status == "ok"), ">2304")
                             for group in (ref, actual)]
                    print(f"  {name} first success C/Rust {first[0]}/{first[1]} bytes, "
                          f"{mismatches} different outcomes at identical budgets")
    if args.csv:
        with args.csv.open("w", newline="") as out:
            writer = csv.writer(out, lineterminator="\n")
            writer.writerow(("case", "engine", *Row.__annotations__))
            writer.writerows(records)
    if args.dense_bytes:
        print(f"{different}/{compared} status differences at equal budgets (0..2304 bytes)")
    print(f"{len(names)} cases, {len(records)} trials, {failures} recovery check failures")
    return int(bool(failures))


if __name__ == "__main__":
    raise SystemExit(main())
