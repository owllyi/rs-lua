"""Compare luac to Lua 5.5.1. Compile and inspect chunks, never execute them."""
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path


# Keep address identity across headers, closure targets, and debug sections.
# Never replace hexadecimal text in literals, filenames, or error messages.
POINTER = re.compile(
    rb"(?m)^((?:main|function) <[^\n]*> \(\d+ instructions? at "
    rb"|(?:constants|locals|upvalues) \(\d+\) for "
    rb"|\t\d+\t\[(?:-|\d+)\]\tCLOSURE +\t\d+ \d+\t; )(0x[0-9a-fA-F]+)([:)]?)$"
)
OPCODE = re.compile(rb"(?m)^\t\d+\t\[(?:-|\d+)\]\t([A-Z0-9]+) *\t")


def listing(data):
    ids = {}

    def replace(m):
        number = ids.setdefault(m[2], len(ids))
        return m[1] + f"@{number}".encode() + m[3]

    return POINTER.sub(replace, data)


def equal(where, want, got):
    if want != got:
        index = next((i for i, (x, y) in enumerate(zip(want, got)) if x != y),
                     min(len(want), len(got)))
        raise SystemExit(f"{where} differs at byte {index}: "
                         f"C {want[index:index+70]!r}, Rust {got[index:index+70]!r}")


def run_checks(reference, rust, sources, root):
    checks = 0

    def pair(*args, stdin=b"", status=0, output=None):
        nonlocal checks
        checks += 1
        results = []
        for executable in (reference, rust):
            # Use the same argv[0] and input paths so even stderr is comparable.
            proc = subprocess.run(["luac", *args], executable=executable, cwd=root,
                                  input=stdin, capture_output=True, timeout=60)
            if proc.returncode != status:
                raise SystemExit(f"{executable} {args}: status {proc.returncode}, "
                                 f"expected {status}: {proc.stderr[:200]!r}")
            stdout = listing(proc.stdout) if "-l" in args else proc.stdout
            chunk = (root / output).read_bytes() if output else b""
            if output:
                (root / output).unlink()
            results.append((stdout, proc.stderr, chunk))
        for field, want, got in zip(("stdout", "stderr", "chunk"), *results):
            equal(f"{args} {field}", want, got)
        return results[1][0], results[1][2]

    opcodes = set()
    prototypes = 0
    for src in sources:
        short, _ = pair("-p", "-l", src)
        full, debug = pair("-l", "-l", "-o", "full", src, output="full")
        stripped, _ = pair("-s", "-o", "-", src)
        # Feed the Rust bytes back to both tools, checking the listing and
        # the name slots added by a full dump of a stripped binary.
        loaded, _ = pair("-p", "-l", "-l", "-", stdin=debug)
        equal(f"{src} binary disassembly", full, loaded)
        _, expanded = pair("-l", "-l", "-o", "expanded", "-", stdin=stripped, output="expanded")
        pair("-p", "-", stdin=expanded)
        opcodes.update(OPCODE.findall(short))
        prototypes += full.count(b"\nconstants (")
    print(f"Lua 5.5.1: {len(sources)} sources, {prototypes} prototypes, {len(opcodes)}/85 opcodes. "
          "Full/stripped chunks, short/full listings, binary reload and expansion matched.")

    # A single additional trusted source exercises the 17-bit LOADKX boundary.
    pool = root / "large-pool.lua"
    with pool.open("w") as f:
        f.write("local x\n")
        for value in range(100000, 100000 + (1 << 17) + 1):
            f.write(f"x={value}\n")
        f.write("return x\n")
    large, _ = pair("-l", "-o", "large.out", pool.name, output="large.out")
    opcodes.update(OPCODE.findall(large))
    if len(opcodes) != 85 or b"LOADKX" not in large:
        raise SystemExit(f"incomplete opcode coverage ({len(opcodes)}/85)")

    code = (b'local x = "0x123abc\\0\\255\\a\\b\\f\\n\\r\\t\\v\\"\\\\"\n'
            b'return function(y) return y + 1, x, 1e-5, 1e14, 1e15, 1.2345678901234567 end\n')
    (root / "-input.lua").write_bytes(code)
    (root / "second.lua").write_bytes(b"print(42)\n")
    pair("-v")
    pair("-v", "-v", "--")
    pair("-v", "-l", "-p", "--", "-input.lua")
    pair("-p", "-l", "-l", "second.lua", "-input.lua")
    pair("-l", "-l", "-o", "table", "-", stdin=b"return {" + b"42," * 1101 + b"}", output="table")
    _, default = pair("--", "-input.lua", output="luac.out")
    (root / "luac.out").write_bytes(default)
    pair("-l")
    pair("-p")
    pair("-p", "-o", "unused", "second.lua")
    equal("implicit input", default, (root / "luac.out").read_bytes())
    if (root / "unused").exists():
        raise SystemExit("parse-only created an output file")
    for prefix in (b"", b"# no newline", b"\xef\xbb\xbf", b"\xef\xbb\xbf#!lua\n"):
        pair("-o", "-", "-", stdin=prefix + code)
        if prefix != b"# no newline":
            pair("-o", "-", "-", stdin=prefix + default)
    pair("-o", "-", "-", stdin=default + b"trailing data")
    pair("-o", "-", "-", "-", stdin=code)
    pair("-l", "-l", "-s", "-o", "merged", "-", "luac.out", "second.lua",
         stdin=code, output="merged")
    stripped, _ = pair("-s", "-o", "-", "-", stdin=code)
    pair("-l", "-l", "-o", "mixed", "-", "second.lua", "luac.out",
         stdin=stripped, output="mixed")
    pair("-l", "-l", "-o", "all.out", *sources, output="all.out")

    for args in ((), ("-o",), ("-o", ""), ("-o", "-p"), ("-ll",), ("-v", "-s"),
                 ("-p", "missing.lua"), ("-p", "."), ("-o", ".", "second.lua")):
        pair(*args, status=1)
    for data in (b"local =", b"return )", b"return (", b"\xff", b"\x1b", b"\x1bnot",
                 b"\x1bLua\x54", default[:-1]):
        pair("-p", "-", stdin=data, status=1)
    # Lua filenames, option text and diagnostic tokens are byte strings.
    pair(b"-\xff", status=1)
    pair("-p", b"missing-\xff.lua", status=1)
    pair("-o", b"missing-\xff/result", "second.lua", status=1)
    raw_path = b"source-\xff.lua"
    for content in (b"local =", b"\x1b"):
        (root / os.fsdecode(raw_path)).write_bytes(content)
        pair("-p", raw_path, status=1)
    for data in (b"local '\xff'", b"function '\xfe'()", b"return 3 '\xff\xfe'",
                 b"return " + b"(" * 500 + b"1" + b")" * 500):
        pair("-p", "-", stdin=data, status=1)
    print(f"{checks} pairs matched, including all 85 opcodes, stdin, combined chunks, "
          "option handling and error exits. No Lua programs executed.")


if __name__ == "__main__":
    reference, tests = sys.argv[1:]
    rust = Path("target/debug/luac").resolve()
    sources = sorted(Path(tests).resolve().glob("*.lua"))
    if len(sources) != 34:
        raise SystemExit(f"expected the 34 Lua 5.5.1 test scripts, got {len(sources)}")
    with tempfile.TemporaryDirectory(dir="target") as tmp:
        run_checks(Path(reference).resolve(), rust, sources, Path(tmp).resolve())
