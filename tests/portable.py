"""Run the unchanged Lua 5.5.1 driver with its portable settings on Linux."""
import hashlib
import os
from pathlib import Path
import resource
import subprocess
import sys
import tempfile


def limits():
    resource.setrlimit(resource.RLIMIT_CORE, (0, 0))
    resource.setrlimit(resource.RLIMIT_AS, (1024**3, 1024**3))


def run(tests, binary, flags):
    # files.lua expects this absolute open to fail. Never touch a real tree.
    if Path("/a").exists() or Path("/a").is_symlink():
        raise RuntimeError("files.lua requires /a to be absent")
    with tempfile.TemporaryDirectory() as temp:
        root = Path(temp)
        (root / "libs").mkdir()
        for line in Path(__file__).with_name("lua551.sha256").read_text().splitlines():
            digest, name = line.split()
            data = (tests / name).read_bytes()
            if hashlib.sha256(data).hexdigest() != digest:
                raise ValueError(f"unexpected Lua suite file {name}")
            (root / name).write_bytes(data)
        result = subprocess.run(
            [binary.resolve(strict=True), "-E", "-e", flags, "all.lua"],
            cwd=root, env={"PATH": "/usr/bin:/bin", "LC_ALL": "C"},
            timeout=120, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT, preexec_fn=limits,
        )
        if result.returncode or b"final OK !!!" not in result.stdout.splitlines():
            sys.stderr.buffer.write(result.stdout[-2000:])
            raise SystemExit(f"{binary} {flags} failed ({result.returncode})")
        if os.environ.get("RS_LUA_MEMORY_TRACE") == "1":
            # all.lua samples immediately before reporting the next file.
            previous = "startup"
            for line in result.stdout.splitlines():
                if b"***** FILE '" in line:
                    previous = line.split(b"***** FILE '", 1)[1].split(b"'", 1)[0].decode()
                if b"total memory:" in line:
                    print(binary.name, flags, "last report", previous, line.decode())
        memory = [line for line in result.stdout.splitlines() if b"total memory:" in line]
        print(binary, flags, "final OK", memory[-1].decode() if memory else "")


if __name__ == "__main__":
    if len(sys.argv) != 4:
        raise SystemExit("usage: portable.py TESTS OFFICIAL CANDIDATE")
    for exe in sys.argv[2:]:
        run(Path(sys.argv[1]), Path(exe), "_U=true")
        run(Path(sys.argv[1]), Path(exe), "_port=true")
