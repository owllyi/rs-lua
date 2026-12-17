"""Bounded source, listing and cross-load checks for Lua 5.5.1 luac.

Run separately from the ordinary CLI suite. All source text is generated
below. A binary is only passed across once both compilers agree on every
byte. None of the generated chunks are executed.
"""
from pathlib import Path
import re
import resource
import subprocess
import sys
import tempfile
from typing import NamedTuple

from luac import equal, listing


class Case(NamedTuple):
    name: str
    src: bytes
    markers: tuple[bytes, ...] = ()
    error: bytes | None = None


def numbers(n):
    return b"local x,t\n" + b"".join(b"x=%d\n" % (i + 100000) for i in range(n))


def captures(n):
    # Spread the upvalues over two scopes to stay below 200 live locals.
    def locals_(a, b):
        return b"local " + b",".join(b"v%d" % i for i in range(a, b)) + b"\nreturn function()\n"

    return (locals_(0, 160) + locals_(160, n) + b"local x\n" +
            b"".join(b"x=v%d\n" % i for i in range(n)) + b"return x end end")


def cases():
    # First K operand in the pool, last in the 8-bit field, and the
    # register fallback after it. A low index must still be reusable.
    for n in (254, 255, 256, 257):
        tail = (b"t={}\nt.first=100000\nt.second=x\nx=t.first\nx=t.second\n"
                b"x=x+100001\nx=x+900001\nreturn x\n")
        access = (b"GETFIELD",) if n == 254 else (b"GETTABLE",)
        yield Case(f"rk-{n}", numbers(n) + tail, access + (b"ADDK",))
    # VARARGPREP, LOADNIL, the assignments and both returns.
    for n in (65535, 65536, 65537):
        text = b"local x\n" + b"x=1\n" * (n - 4) + b"return x\n"
        yield Case(f"pc-{n}", text, (b"(%d instructions at " % n,))
    for name, header, last in (("numeric", b"for i=1,1 do", 131070),
                               ("generic", b"for i in function()end do", 131069)):
        start = b"local x=0\n" + header + b"\n"
        yield Case(f"{name}-max", start + b"x=1\n" * last + b"end\nreturn x",
                   (b"FORLOOP", b"131071\t; to "))
        yield Case(f"{name}-overflow", start + b"x=1\n" * (last + 1) + b"end\nreturn x",
                   error=b"control structure too long near 'end'")
    yield Case("array-offset", b"return {" + b"1," * 65537 + b"}", (b"SETLIST", b"EXTRAARG"))
    # ERRNNIL has a sentinel at Bx == 0. LOADKX uses EXTRAARG at 2^17.
    yield Case("pool-integers", numbers(131070) +
               b"global first,second=900001,900002\nfirst,second=second,first\nreturn x",
               (b"131074 constants", b"LOADKX", b"EXTRAARG \t131072", b"0\t; ?"))
    # A child references both the first and last string in the dump cache.
    strings = b"".join(b'x="key%d"\n' % i for i in range(131073))
    yield Case("pool-strings", b"local x\n" + strings +
               b"return function()return 'key0','key131072' end",
               (b"131073 constants", b"LOADKX", b"EXTRAARG \t131072"))
    for n in (127, 128, 129, 65536):
        gap = b"\n" * n
        yield Case(f"line-gap-{n}", b"local x\nx=x+" + gap + b"1\nreturn x")
        yield Case(f"line-fix-{n}", b"local x,f\nx=-" + gap + b"x\nx=f(" + gap +
                   b")\nfor i in f do x=1" + gap + b"end\nreturn x")
    yield Case("long-line", b"local x=[==[" + b"a" * 262145 + b"]==];return x")
    name = b"x" * 65537
    yield Case("long-name", b"local " + name + b"=42;return " + name)
    for kind, head, n in (("named", b"local function f()\n", 196),
                          ("anonymous", b"return function()\n", 98)):
        for count in (n, n + 1):
            text = b"local x=1\n" + head * count + b"return x\n" + b"end\n" * count
            error = b"C stack overflow" if count > n else None
            yield Case(f"{kind}-{count}", text, (b"CLOSURE",), error)
    yield Case("captures-255", captures(255), (b"255 upvalues",))
    yield Case("captures-256", captures(256), error=b"too many upvalues (limit is 255)")
    for n in (32767, 32768):
        yield Case(f"locals-{n}", b"do local x=1 end\n" * n, (b"32767 locals",),
                   b"too many local variables (limit is 32767)" if n == 32768 else None)
    for n in (32766, 32767):
        yield Case(f"declarations-{n}", b"global a" + b",a" * (n - 1),
                   error=b"too many variable declarations (limit is 32767)" if n == 32767 else None)
    yield Case("single-vararg", b"local x,y,z\nx=(...)\ny=...\nx,y=...,(...)\nreturn x,y,...",
               (b"VARARG   \t0 0 2", b"VARARG   \t1 0 2"))


def cap_child():
    # The largest source is <2 MiB. Run one compiler at a time and avoid
    # raising any lower limits already set by the caller.
    for key, cap in ((resource.RLIMIT_CPU, 8), (resource.RLIMIT_AS, 192 << 20),
                     (resource.RLIMIT_FSIZE, 24 << 20), (resource.RLIMIT_CORE, 0)):
        soft, _ = resource.getrlimit(key)
        if soft != resource.RLIM_INFINITY:
            cap = min(cap, soft)
        resource.setrlimit(key, (cap, cap))


def compare(case, compilers, root):
    if len(case.src) > 2 << 20:
        raise SystemExit(f"source bound exceeded: {case.name}")

    def pair(stage, options, inputs):
        # inputs are in producer order. Each compiler reads the other
        # compiler's bytes. Both text loads get identical generated text.
        where = f"{case.name} {stage}"
        results = []
        for exe, data in zip(compilers, reversed(inputs)):
            target = root / "result.bin"
            stream = root / "listing.txt"
            with stream.open("wb") as out:
                proc = subprocess.run(["luac", *options, "-o", target.name, "-"],
                                      cwd=root, executable=exe, input=data, stdout=out,
                                      stderr=subprocess.PIPE, timeout=15, preexec_fn=cap_child,
                                      env={"LC_ALL": "C"})
            if proc.returncode != int(case.error is not None):
                raise SystemExit(f"{where} {exe.name} status {proc.returncode}, {proc.stderr[:200]!r}")
            if case.error is not None:
                if case.error not in proc.stderr or target.exists() or stream.stat().st_size:
                    raise SystemExit(f"{where} unexpected failure output: {proc.stderr[:200]!r}")
                chunk = b""
            else:
                if proc.stderr or not target.is_file():
                    raise SystemExit(f"{where} missing dump or unexpected stderr: {proc.stderr[:200]!r}")
                chunk = target.read_bytes()
                target.unlink()
                if not chunk.startswith(b"\x1bLua\x55"):
                    raise SystemExit(f"{where} missing Lua 5.5 header")
            results.append((chunk, listing(stream.read_bytes()), proc.stderr))
        for label, a, b in zip(("chunk", "listing", "stderr"), *results):
            equal(f"{where} {label}", a, b)
        return (results[0][0], results[1][0]), results[0][1]

    input_pair = (case.src, case.src)
    full, detail = pair("full", ["-l", "-l"], input_pair)
    stripped, short = pair("strip", ["-l", "-s"], input_pair)
    if case.error is not None:
        print(f"{case.name}: matching diagnostic and failure status")
        return 2
    for text in case.markers:
        if text not in detail:
            raise SystemExit(f"{case.name} did not exercise {text!r}")
    if not short or b"\nconstants (" in short or b"\nconstants (" not in detail:
        raise SystemExit(f"{case.name} unexpected short/full listing")
    reloaded, disassembled = pair("full reload", ["-l", "-l"], full)
    equal(f"{case.name} full round trip", full[0], reloaded[0])
    equal(f"{case.name} source and binary listings", detail, disassembled)
    # Expanding a stripped chunk reintroduces null upvalue-name entries.
    # Strip that expanded chunk again before comparing with the original.
    expanded, _ = pair("strip reload", ["-l", "-l"], stripped)
    restripped, _ = pair("expanded reload", ["-s"], expanded)
    equal(f"{case.name} stripped round trip", stripped[0], restripped[0])
    header = re.search(rb"main <stdin:[^\n]+> \((\d+) instructions? at @0\)\n"
                       rb"[^\n]*, (\d+) constants?, (\d+) functions?", detail)
    if not header:
        raise SystemExit(f"{case.name} missing root listing")
    pc, constants, _ = (int(n) for n in header.groups())
    print(f"{case.name}: main {pc} instructions, {constants} constants, "
          f"{len(full[0])}/{len(stripped[0])} bytes")
    return 5


def host_limits(hosts):
    results = []
    with tempfile.TemporaryDirectory(dir="target") as tmp:
        for host in hosts:
            proc = subprocess.run([Path(host).resolve()], cwd=tmp, env={"LC_ALL": "C"},
                                  input=b"", capture_output=True, timeout=15, preexec_fn=cap_child)
            if proc.returncode or proc.stderr:
                raise SystemExit(f"{host} status {proc.returncode}: {proc.stderr[:300]!r}")
            results.append(proc.stdout)
    equal("parser-limit host reports", *results)
    print(results[0].decode().rstrip())


if __name__ == "__main__":
    if len(sys.argv) not in (2, 3, 5):
        raise SystemExit("usage: luac_bounds.py LUA_SRC [RUST_LUAC [C_HOST RUST_HOST]]")
    if len(sys.argv) == 5:
        host_limits(sys.argv[3:])
    reference = Path(sys.argv[1]).resolve() / "luac"
    rust = Path(sys.argv[2] if len(sys.argv) > 2 else "target/release/luac").resolve()
    compiled = errors = pairs = 0
    for case in cases():
        with tempfile.TemporaryDirectory(dir="target") as tmp:
            pairs += compare(case, (reference, rust), Path(tmp).resolve())
        if case.error is None:
            compiled += 1
        else:
            errors += 1
    print(f"{compiled} compilations, {errors} expected failures, {pairs} luac pairs. "
          "Full and stripped round trips matched. No chunks executed.")
