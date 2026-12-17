"""Isolated Linux wait-status diagnostic, supplemental to standalone.py."""
import signal
import subprocess
import sys
import tempfile
from pathlib import Path

from official_api import INPUTS, ROOT, TARGET, reviewed

src, tests = (Path(p).resolve() for p in sys.argv[1:])
lines = reviewed(tests / "files.lua", INPUTS["files.lua"])
signal.signal(signal.SIGHUP, signal.SIG_DFL)
signal.pthread_sigmask(signal.SIG_UNBLOCK, {signal.SIGHUP})
outputs = []
for name, inc, lib, exe in (
    ("C", src, src / "liblua.a", src / "lua"),
    ("Rust", ROOT / "src/c_api/include", TARGET / "release/librs_lua.a", TARGET / "release/lua"),
):
    with tempfile.TemporaryDirectory(dir=TARGET) as tmp:
        work = Path(tmp)
        (work / "lua").symlink_to(exe)
        (work / "process.lua").write_text(
            'local progname = \'"./lua"\'\n' + "".join(lines[793:820]), encoding="ascii")
        subprocess.run(["cc", "-Wall", "-Wextra", "-Werror", "-O2", "-I", inc,
                        ROOT / "tests/c/process_status.c", lib, "-Wl,--wrap=system",
                        "-ldl", "-lm", "-lpthread", "-o", "host"], cwd=work, check=True)
        out = subprocess.check_output(["./host"], cwd=work, timeout=20)
        print(name, out.decode())
        outputs.append(out)
if outputs[0] != outputs[1]:
    raise SystemExit("process status traces differ")
