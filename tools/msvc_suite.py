"""Windows portable suite and lifecycle stress, using the pinned upstream archive."""
from pathlib import Path
import hashlib
import os
import subprocess
import tarfile
import tempfile

root = Path("target/msvc").resolve()
archive = root / "tests.tar.gz"
digest = "da07b543872dc0bb2ff12aabd0c248578d78df3eb6b67efdc537a46d455c7f31"
if hashlib.sha256(archive.read_bytes()).hexdigest() != digest:
    raise ValueError("expected the official Lua 5.5.1 test archive")
engines = [Path(os.environ["LUA_SRC"]).resolve() / "lua.exe"]
engines += [root / mode / "release/lua.exe" for mode in ("c", "full")]
for exe in engines:
    print(exe, flush=True)
    with tempfile.TemporaryDirectory(dir=root) as scratch:
        with tarfile.open(archive) as tar:
            tar.extractall(scratch, filter="data")
        suite = Path(scratch) / "lua-5.5.1-tests"
        files = suite / "files.lua"
        source = files.read_bytes().replace(b'io.output("/dev/null")', b'io.output("NUL")')
        start = source.index(b'  local f = io.output("/dev/full")')
        end = source.index(b'\nend', start)
        files.write_bytes(source[:start] + source[end:])
        run = subprocess.run([exe, "-E", "-e", "_port=true", "all.lua"],
                             cwd=suite, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        (root / (exe.parents[1].name + "-suite.log")).write_bytes(run.stdout)
        if run.returncode or b"final OK !!!" not in run.stdout:
            raise RuntimeError(run.stdout[-1000:])
        print("portable suite OK", flush=True)
    subprocess.run([exe, "-E", "tests/coroutine_churn.lua"], check=True)
