"""Replay the reviewed foreground tests in Lua 5.5.1's main.lua.

python3 tools/main_subset.py /path/to/lua/src /path/to/tests target/release/lua

Keep the Lua assertions. A synchronous driver replaces the shell, replays
prior results and hands one reviewed request at a time to each interpreter.
No shell, pipelines, background jobs, signal tests or device paths are run.
The result is a subset, separate from tools/official.py and tools/lua_cli.py.
See target/main-subset.csv for the call sites and manual overlap annotations.
"""
import csv
import hashlib
import os
from pathlib import Path
import re
import shlex
import subprocess
import sys
import tempfile
from typing import NamedTuple

ROOT = Path(__file__).resolve().parents[1]
SHA256 = {
    "main.lua": "844d13f96bdbf03a554b8b466fdf21aeac2bcddb907ad2b971814c994898d457",
    "libs/lib22.c": "841412145e4d6150e2323a95f78c1833595a8e0e315daf21777ae42351ea3e02",
}
SKIP = (
    (14, 14, "external shell availability check"),
    (521, 535, "unavailable test-only T library and MEMLIMIT mode"),
    (550, 599, "background jobs, signals, device, sleep and unbounded workloads"),
)
REPLACE = {
    18: (b"os.tmpname()", b"'prog'"),
    19: (b"os.tmpname()", b"'other'"),
    20: (b"os.tmpname()", b"'out'"),
    67: (b"os.execute", b"checked_run"),
    75: (b"os.execute", b"checked_run"),
    # Never ask dlopen to search the host for an unknown bare library.
    204: (b"xuxu", b"./xuxu"),
    208: (b"xuxu", b"%./xuxu"),
    280: (b"/dev/null", b"discard"),
    387: (b"/dev/null", b"discard"),
}
MARKER = b"\n#reviewed-request\n"
GUARD = r"""
local finish, open, remove = os.exit, io.open, os.remove
local function blocked() error("operation outside main.lua subset") end
os.exit, os.execute, os.rename, os.tmpname, os.setlocale = blocked, blocked, blocked, blocked, blocked
io.popen, io.tmpfile = blocked, blocked
package.path, package.cpath, package.searchers, package.loadlib = "", "", {}, blocked
local function path(p)
  assert(p == "prog" or p == "other" or p == "out")
  return p
end
function io.open(p, mode) return open(path(p), mode) end
function os.remove(p) return remove(path(p)) end
local function contents(p)
  local f = io.open(p, "rb")
  if not f then return nil end
  local data = f:read("a")
  assert(f:close())
  return data
end
local function field(len)
  local n = assert(tonumber(len))
  if n < 0 then return nil end
  if n == 0 then return "" end
  local value = assert(io.read(n))
  assert(#value == n)
  return value
end
function checked_run(command)
  local record = io.read("l")
  if not record then
    io.write("\n#reviewed-request\n", command)
    io.flush()
    finish(0)
  end
  local rc, c, p, q, o = record:match("^(%d+) (%d+) (%-?%d+) (%-?%d+) (%-?%d+)$")
  assert(field(c) == command, "different CLI command")
  assert(field(p) == contents("prog"), "different program")
  assert(field(q) == contents("other"), "different second program")
  local output = field(o)
  if output then
    local f = assert(io.open("out", "wb"))
    assert(f:write(output))
    assert(f:close())
  end
  return rc == "0"
end
"""

# Lines in the 228-case tools/lua_cli.py inventory. Same invocation means
# identical argv and explicit Lua input, excluding the capture destination.
# Equivalent allows changing fixture names, whitespace or example values.
# Related means the new case exercises a combination or behavior absent
# from that earlier example. These are manual mappings, never pass counts.
INVENTORY = "446727af161467f563526bcf3d25a573795ec49e9796887ab5d355abd3f3607c"
SAME = {79: 35, 81: 35, 510: 105, 511: 105, 512: 105, 513: 105, 514: 105,
        515: 66, 516: 110, 517: 66, 518: 106}
EQUIVALENT = {
    96: 95, 99: 195, 105: 87, 109: 87, 113: 57, 118: 90, 121: 90, 124: 90, 127: 90,
    131: 96, 143: 120, 152: 120, 162: 49, 167: 116, 171: 113, 180: 122,
    210: 212, **{n: 118 for n in range(230, 236)}, 241: 130,
    275: 98, 277: 99, 280: 216, 284: 214, 288: 221, 291: 221, 300: 196,
    314: 131, 328: 136, 365: 55, 368: 38, 378: 224, 382: 225, 387: 226, 394: 227,
    417: 231, 432: 158, 435: 150, 459: 87, 463: 85, 479: 199, 481: 199, 483: 199,
    485: 199, 487: 199,
}
RELATED = {88: 62, 139: 120, 148: 120, 157: 47, 206: 211, 246: 125, 251: 126, 267: 97,
           272: 130, 352: 138, 402: 64, 455: 65, 468: 143, 472: 39, 500: 204}
NEW = {187}


class Request(NamedTuple):
    command: bytes
    prog: bytes | None
    other: bytes | None


class Result(NamedTuple):
    status: int
    stdout: bytes
    stderr: bytes | None
    out: bytes | None


def reviewed(tests, name):
    data = (tests / name).read_bytes()
    digest = hashlib.sha256(data).hexdigest()
    if digest != SHA256[name]:
        raise SystemExit(f"unreviewed {name} SHA-256 {digest}")
    print(f"Reviewed {name} SHA-256 {digest}")
    return data


def select(raw):
    lines = raw.splitlines(keepends=True)
    if len(lines) != 600:
        raise SystemExit("unexpected main.lua line count")
    sites = []
    for first, last, reason in SKIP:
        print(f"  omit {first}-{last}  {reason}")
        lines[first - 1:last] = [b"\n"] * (last - first + 1)
    for n, (before, after) in REPLACE.items():
        if lines[n - 1].count(before) != 1:
            raise SystemExit(f"unexpected main.lua:{n}")
        lines[n - 1] = lines[n - 1].replace(before, after)
        print(f"  replace {n}  {before.decode()} -> {after.decode()}")
    for n, line in enumerate(lines, 1):
        m = re.match(rb"\s*(RUN|NoRun)\(", line)
        if m:
            for site in (range(230, 236) if n == 219 else [n]):
                sites.append((site, m[1] == b"NoRun"))
    groups = (SAME, EQUIVALENT, RELATED, NEW)
    if len(sites) != sum(map(len, groups)) or {n for n, _ in sites} != set().union(*groups):
        raise SystemExit("command inventory does not cover the selected call sites")
    print("  restrict 241, 272  local module search only")
    print("  restrict 251  private build of the reviewed lib22.c only")
    print("  redirect 280, 387  capture and discard stdout in memory")
    source = b"".join(lines)
    for forbidden in (b"os.execute", b"io.popen", b"os.tmpname", b"/dev/", b"runback",
                      b"kill(", b"while true", b"sleep ", b"/tmp/", b"os.rename", b"io.tmpfile",
                      b"package.loadlib", b"dofile(", b"loadfile("):
        if forbidden in source:
            raise SystemExit(f"unexpected source operation {forbidden!r}")
    return source, sites


def encode(request, result):
    fields = (*request, result.out)
    lengths = [len(data) if data is not None else -1 for data in fields]
    header = " ".join(map(str, [result.status, *lengths])) + "\n"
    return header.encode() + b"".join(data or b"" for data in fields)


def read_file(folder, name):
    file = folder / name
    return file.read_bytes() if file.is_file() else None


def replay(exe, source, record, root, expect_missing=False):
    # End each foreground process before starting the next. No process
    # remains waiting for a request to be serviced by another process.
    with tempfile.TemporaryDirectory(dir=root) as d:
        folder = Path(d)
        (folder / "main-subset.lua").write_bytes(source)
        p = subprocess.run(["lua", "-E", "-e", GUARD, "main-subset.lua"],
                           executable=exe, input=record, cwd=folder, capture_output=True,
                           env={"LC_ALL": "C", "PATH": ""})
        if expect_missing and p.returncode == 1 and p.stderr.startswith(
                b"lua: main-subset.lua:212: assertion failed!\n"):
            return p.stdout, p.stderr
        if expect_missing or p.returncode or p.stderr:
            raise SystemExit(f"{exe} assertion replay exited {p.returncode}\n"
                             f"{p.stdout!r}\n{p.stderr!r}")
        output, marker, command = p.stdout.partition(MARKER)
        if not marker:
            return output, None
        return output, Request(command, read_file(folder, "prog"), read_file(folder, "other"))


def build_module(source, data, root):
    # The official makefile maps lib2-v2.so to lib22.c. Only this reviewed
    # in-memory source is compiled. Never run a makefile or load a prebuilt .so.
    path = root / "lib2-v2.so"
    subprocess.run(["cc", "-std=c11", "-fPIC", "-shared", "-O2", "-I", source,
                    "-x", "c", "-", "-o", path], cwd=root, input=data, check=True,
                   env={"PATH": os.defpath, "LC_ALL": "C", "TMPDIR": str(root)})
    return path.read_bytes()


# Fixed redirections are simulated in memory. shlex splits quoted argv only.
# No shell receives a string, even for env, echo or the deliberately bad flags.
OUTPUTS = ((" > discard 2> out", "stderr"), (" >out 2>&1", "merged"),
           (" > out 2>&1", "merged"), (" 2> out", "stderr"), (" > out", "stdout"))
ENV_VALUES = {
    "LUA_INIT": {"", "X=tonumber(arg[1])", "X=3", "@prog", "error('msg')",
                 "error(10)", "warn('@allow')"},
    "LUA_PATH": {"x", "xxx", ";", ";;", "a;;b", ";;b", "a;;", "a;b;;c", "?;;"},
    "LUA_CPATH": {"xuxu", "x", "xxx", "./libs/?.so"},
    "LUA_INIT_5_5": {"X=10"}, "LUA_PATH_5_5": {"y"}, "LUA_CPATH_5_5": {"yacc"},
    "LUA_READLINELIB": {"./xuxu"},
}
ECHO = {99, 131, 206, 210, 275, 277, 280, 284, 288, 291, 300}
REDIRECT = {88: "prog", 96: "prog", 272: "other", 378: "prog", 382: "prog",
            387: "prog", 394: "prog", 402: "prog", 417: "prog", 455: "prog"}


def parse(site, request):
    command = request.command.decode("ascii")
    stream = None
    for suffix, target in OUTPUTS:
        if command.endswith(suffix):
            command, stream = command.removesuffix(suffix), target
            break
    args = shlex.split(command)
    stdin = b""
    if site in ECHO:
        if len(args) < 4 or args[0] != "echo" or args[2] != "|":
            raise SystemExit(f"unexpected pipe at main.lua:{site}")
        stdin = (args[1] + "\n").encode()
        args = args[3:]
    if site in REDIRECT:
        name = REDIRECT[site]
        if args[-2:] != ["<", name]:
            raise SystemExit(f"unexpected input at main.lua:{site}")
        stdin = getattr(request, name)
        args = args[:-2]
    env = {"LC_ALL": "C", "PATH": "", "HOME": ".", "INPUTRC": "./inputrc", "TERM": "dumb",
           "LUA_PATH": "", "LUA_CPATH": ""}
    if args[:1] == ["env"]:
        args.pop(0)
        if args[0] == "-i":
            args.pop(0)
            env = {}
        while args[0] != "lua":
            key, value = args.pop(0).split("=", 1)
            if value not in ENV_VALUES.get(key, set()):
                raise SystemExit(f"unexpected environment at main.lua:{site}")
            env[key] = value
    invalid = any("/" in token or token in {"|", "&", ">", "<", ";"} for token in args)
    if args[:1] != ["lua"] or stdin is None or invalid:
        raise SystemExit(f"unexpected operation at main.lua:{site}")
    if site in (241, 272):
        # The first local search must succeed, never fall back to host paths.
        if env["LUA_PATH"] != "?;;" or not request.prog or not request.other:
            raise SystemExit("missing local -l fixtures")
        env["LUA_PATH"] = "?"
    if site == 251 and env["LUA_CPATH"] != "./libs/?.so":
        raise SystemExit("unexpected module path")
    return args, stdin, env, stream


def launch(exe, site, request, module, root):
    args, stdin, env, stream = parse(site, request)
    with tempfile.TemporaryDirectory(dir=root) as d:
        folder = Path(d)
        (folder / "inputrc").write_bytes(b"")
        for name in ("prog", "other"):
            data = getattr(request, name)
            if data is not None:
                (folder / name).write_bytes(data)
        if site == 251:
            (folder / "libs").mkdir()
            (folder / "libs/lib2-v2.so").write_bytes(module)
        p = subprocess.run(args, executable=exe, cwd=folder, input=stdin, env=env,
                           stdout=subprocess.PIPE,
                           stderr=subprocess.STDOUT if stream == "merged" else subprocess.PIPE)
        if p.returncode < 0:
            raise SystemExit(f"{exe} exited abnormally at main.lua:{site} ({p.returncode})")
        if stream is None:
            out = read_file(folder, "out")
        else:
            out = p.stderr if stream == "stderr" else p.stdout
        return Result(p.returncode, p.stdout, p.stderr, out)


def overlap(n):
    for label, mapping in (("same", SAME), ("equivalent", EQUIVALENT), ("related", RELATED)):
        if n in mapping:
            return label, mapping[n]
    return "new", ""


def check(source, sites, reference, rust, module, root):
    records = [bytearray(), bytearray()]
    rows, failures, outputs = [], [], {}
    host_limit = False
    for site, negative in sites:
        _, request = replay(reference, source, records[0], root)
        if request is None:
            raise SystemExit(f"reference did not reach main.lua:{site}")
        # Both children get only the reviewed reference-generated inputs.
        # The final Rust replay checks its own generated bytes against them.
        c, rs = [launch(exe, site, request, module, root) for exe in (reference, rust)]
        if bool(c.status) != negative:
            raise SystemExit(f"unexpected reference exit at main.lua:{site}: {request.command!r} {c!r}")
        for record, result in zip(records, (c, rs)):
            record.extend(encode(request, result))
        if c != rs:
            failures.append(site)
            print(f"  FAIL {site} {request.command!r}\n    C {c!r}\n    Rust {rs!r}")
        if site == 210 and b"warning: unable to load readline library 'libreadline.so'" in c.out:
            if c != rs or b"xuxu" in c.out or c.out.count(b"warning") != 1:
                raise SystemExit("unexpected -E readline diagnostic")
            # Exercise the exact assertion first. Do not alter the host,
            # supply a pretend readline library, or hide any child bytes.
            left, right = [replay(exe, source, record, root, expect_missing=True)
                           for exe, record in zip((reference, rust), records)]
            if left != right:
                raise SystemExit(f"main.lua:212 assertion reports differ: {left!r} {right!r}")
            host_limit = True
            print("  HOST LIMIT main.lua:212 fails under both CLIs: default libreadline.so missing.")
            lines = source.splitlines(keepends=True)
            lines[211] = b"  getoutput() -- line 212 checked separately\n"
            source = b"".join(lines)
        outputs[site] = c.out, rs.out
        rows.append([219 if 230 <= site <= 235 else site, site, "NoRun" if negative else "RUN",
                     *overlap(site), c.status, rs.status, c.stdout == rs.stdout,
                     c.stderr == rs.stderr if c.stderr is not None else "merged",
                     c.out == rs.out, c == rs, 212 if site == 210 and host_limit else ""])
    with (ROOT / "target/main-subset.csv").open("w", newline="") as f:
        writer = csv.writer(f)
        writer.writerow(("call_line case_line kind overlap lua_cli_line c_status rust_status "
                         "stdout_match stderr_match outfile_match matched host_limit_line").split())
        writer.writerows(rows)
    count = len(sites)
    print(f"main.lua reviewed foreground subset: {count - len(failures)}/{count} commands matched "
          f"at {len({row[0] for row in rows})} call sites.")
    print(f"Manual overlap with 228 CLI cases: {len(SAME)} same invocation (including two -v), "
          f"{len(EQUIVALENT)} equivalent, {len(RELATED)} related, {len(NEW)} separate.")
    omitted = sum(last - first + 1 for first, last, _ in SKIP)
    changed = len(REPLACE) + int(host_limit)
    print(f"Combined replay retains {600 - omitted - changed} original lines, "
          f"changes {changed}, omits {omitted}. See target/main-subset.csv.")
    # Original lines 189-190 recheck 'output' and never compare the new 'out'.
    if outputs[180] != outputs[187]:
        raise SystemExit("extra -E vs empty-environment comparison failed")
    c, rs = [replay(exe, source, record, root)
             for exe, record in zip((reference, rust), records)]
    if c != rs or c[1] is not None or not c[0].endswith(b"OK\n") or failures:
        raise SystemExit(f"failed command lines {failures}, replay C {c!r}, Rust {rs!r}")
    print("Both retained assertion replays and the additional -E comparison passed.")
    if host_limit:
        print("Original assertion 212 was checked separately and failed on both hosts.")
    print("Full main.lua was not run.")


def main():
    src, tests, rust = (Path(p).resolve(strict=True) for p in sys.argv[1:])
    raw = reviewed(tests, "main.lua")
    native = reviewed(tests, "libs/lib22.c")
    source, sites = select(raw)
    historical = ROOT / "tools/lua_cli.py"
    if not historical.is_file() or hashlib.sha256(historical.read_bytes()).hexdigest() != INVENTORY:
        print("Overlap annotations describe only the prior 228-case inventory " + INVENTORY)
    (ROOT / "target").mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=ROOT / "target", prefix="lua-main-") as d:
        root = Path(d)
        module = build_module(src, native, root)
        check(source, sites, src / "lua", rust, module, root)


if __name__ == "__main__":
    main()
