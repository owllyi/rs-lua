"""Exercise pinned native fixtures in separate Lua states on both hosts."""
from pathlib import Path
import argparse
import subprocess
import tempfile

from runner import restrict


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ("modules", "reference", "candidate"):
        parser.add_argument(arg, type=Path)
    args = parser.parse_args()
    script = Path(__file__).resolve().with_suffix(".lua")
    for grammar in ("lpeg", "lpeglabel"):
        for binary in (args.reference, args.candidate):
            with tempfile.TemporaryDirectory() as cwd:
                p = subprocess.run(
                    [binary.resolve(), "-E", script, args.modules.resolve(), grammar],
                    cwd=cwd, env={"LC_ALL": "C"}, preexec_fn=restrict,
                    stdin=subprocess.DEVNULL, capture_output=True, timeout=30,
                )
            if (p.returncode or p.stderr or
                    p.stdout != b"native: 256 suspended, 192 resumed, 64 cancelled\n"):
                raise RuntimeError((binary, grammar, p.returncode, p.stdout, p.stderr))
            print(binary, grammar, p.stdout.decode().strip())


if __name__ == "__main__":
    main()
