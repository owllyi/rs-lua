"""Run reviewed ranges of Lua 5.5.1's files.lua, never the whole script.

Usage: python3 tools/files_subset.py /path/to/lua/src /path/to/tests target/release/lua

Only source bytes matching the reviewed SHA-256 digest are accepted. Each
launch uses a fresh private working directory. Source line numbers are
preserved, including on failure. No shell or third-party module is needed.
"""
import hashlib
from pathlib import Path
import subprocess
import sys
import tempfile


SHA256 = "fe0469dd776f79ae0ffb8a09a011c379b290539d2cb6bc4afc0f22c597792b86"
SKIP = (
    (48, 49, "absolute write probe outside the working directory"),
    (73, 73, "locale mutation, start the child in the C locale instead"),
    (466, 480, "device writes and flushes"),
    (718, 746, "test-only nonblocking pipe, device writes and child command"),
    (769, 820, "external commands, subprocesses and signals"),
    (823, 828, "anonymous temporary stream outside the working directory"),
    (971, 977, "elapsed-time assertion"),
    (1000, 1001, "wall-clock text differs across processes"),
)
# The parent directory is fresh, private and empty for each launch. The
# two former os.tmpname calls are the only changes to retained Lua lines.
REPLACE = {
    51: b'local file = "first.tmp"\n',
    61: b'local otherfile = "second.tmp"\n',
}
# Groups use the original preamble and any setup they need. Keep the
# stream setup with the checks that read its records. Including line 830
# closes the original file-open conditional in each standalone file check.
GROUPS = {
    "streams and GC": ((1, 127), (250, 337), (830, 830)),
    "scope and numbers": ((1, 61), (128, 196), (210, 249), (830, 830)),
    "yield in dofile": ((1, 61), (197, 209), (830, 830)),
    "read and write errors": ((1, 61), (338, 428), (830, 830)),
    "iteration and close": ((1, 61), (423, 465), (830, 830)),
    "lines and loadfile": ((1, 61), (481, 636), (830, 830)),
    "buffers and large files": ((1, 61), (637, 717), (747, 768), (821, 830)),
    "calendar": ((1, 27), (831, 1004)),
}
# Reject unexpected external effects even if a reviewed test takes a
# different branch in the implementation being checked. require("debug")
# resolves to a library already registered by the stand-alone interpreter.
GUARD = """local function disabled() error('disabled in files.lua subset') end
os.execute, os.exit, os.setlocale, os.tmpname = disabled, disabled, disabled, disabled
io.popen, io.tmpfile = disabled, disabled
package.path, package.cpath, package.searchers, package.loadlib = '', '', {}, disabled
"""


def reviewed(path):
    data = path.read_bytes()
    actual = hashlib.sha256(data).hexdigest()
    if actual != SHA256:
        raise SystemExit(f"unreviewed files.lua, refusing to run (sha256 {actual})")
    lines = data.splitlines(keepends=True)
    if len(lines) != 1004:
        raise SystemExit("unexpected line count")
    print(f"Reviewed files.lua SHA-256 {actual} (subset only)")
    for first, last, reason in SKIP:
        print(f"  omit {first}-{last}  {reason}")
    for n, replacement in REPLACE.items():
        print(f"  replace {n}  {replacement.decode().strip()}")
    return lines


def select(lines, ranges):
    chunks = []
    for n, line in enumerate(lines, 1):
        include = any(i <= n <= j for i, j in ranges)
        skip = any(i <= n <= j for i, j, _ in SKIP)
        chunks.append(REPLACE.get(n, line) if include and not skip else b"\n")
    data = b"".join(chunks)
    for disallowed in (b"os.execute", b"os.exit", b"os.setlocale", b"os.tmpname()",
                       b"io.popen", b"io.tmpfile", b"/dev/", b"/a/b/", b"/tmp/"):
        if disallowed in data:
            raise SystemExit(f"unexpected operation {disallowed!r}")
    return data


def launch(executable, source, target):
    # Passing empty input creates a pipe (the invalid-seek test requires it).
    # Only the selected interpreter runs. Do not inherit user startup code,
    # module search paths, library overrides or terminal configuration.
    with tempfile.TemporaryDirectory(prefix="lua-files-", dir=target) as work:
        (Path(work) / "files-subset.lua").write_bytes(source)
        return subprocess.run(
            ["lua", "-E", "-e", GUARD, "files-subset.lua"], executable=executable,
            cwd=work, input=b"", capture_output=True, env={"LC_ALL": "C", "TZ": "UTC0", "PATH": ""},
        )


def main():
    src, tests, rust = (Path(p).resolve() for p in sys.argv[1:])
    target = Path("target").resolve(strict=True)
    lines = reviewed(tests / "files.lua")
    groups = {**GROUPS, "combined subset": ((1, len(lines)),)}
    failures = []
    for group, ranges in groups.items():
        source = select(lines, ranges)
        label = ", ".join(f"{a}-{b}" for a, b in ranges)
        c = launch(src / "lua", source, target)
        markers = []
        if group != "calendar":
            markers.append(b"testing i/o\n")
        if group in ("calendar", "combined subset"):
            markers.append(b"testing date/time\n")
        if c.returncode or c.stderr or any(m not in c.stdout for m in markers):
            raise SystemExit(f"reference failed in {group} ({label})\n{c.stdout!r}\n{c.stderr!r}")
        rs = launch(rust, source, target)
        if rs.returncode == 0 and rs.stdout == c.stdout and rs.stderr == c.stderr:
            print(f"  PASS {group} ({label})")
        else:
            failures.append(group)
            print(f"  FAIL {group} ({label})\n    C stdout {c.stdout!r}\n"
                  f"    Rust exit {rs.returncode} stdout {rs.stdout!r} stderr {rs.stderr!r}")
    passed = sum(name not in failures for name in GROUPS)
    combined = "failed" if "combined subset" in failures else "matched"
    print(f"files.lua reviewed subset {passed}/{len(GROUPS)} groups matched. "
          f"Combined subset {combined}. The complete official script was not run.")
    if failures:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
