"""Sample allocation deltas through a read-only debug hook in separate processes.

Run after building the c-api release library.
python3 -B tools/observe_layout.py "$LUA_SRC" "$LUA_TESTS"
"""
import argparse
from pathlib import Path
import subprocess
import tempfile

import official_api as api


def compile_probe(work, tag, include, library):
    output = work / ("observer-" + tag)
    subprocess.run(["cc", "-std=c11", "-Wall", "-Wextra", "-Werror", "-O2",
                    "-fno-strict-aliasing", "-I", work, "-I", include, api.ROOT / "tests/c/observe_layout.c",
                    library, "-Wl,--export-dynamic", "-ldl", "-lm", "-lpthread",
                    "-o", output], check=True)
    return output


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("src", type=Path)
    parser.add_argument("tests", type=Path)
    args = parser.parse_args()
    cases = {k: ("api.lua", [(1, 26), api.PARTS[k]], b"") for k in ("fixed", "finalizers")}
    failed = 0
    with tempfile.TemporaryDirectory(dir=api.TARGET) as temp:
        work = Path(temp)
        api.generate(work, args.tests, cases)
        hosts = {
            "C": compile_probe(work, "c", args.src, args.src / "liblua.a"),
            "Rust": compile_probe(work, "rs", api.ROOT / "src/c_api/include",
                                  api.TARGET / "release/librs_lua.a"),
        }
        for key in cases:
            for tag, host in hosts.items():
                with tempfile.TemporaryDirectory(dir=api.TARGET) as cwd:
                    proc = subprocess.run(
                        [host, key], cwd=cwd, timeout=12, preexec_fn=api.limits,
                        capture_output=True, stdin=subprocess.DEVNULL,
                        env={"LC_ALL": "C", "LUA_PATH": "", "LUA_CPATH": "",
                             "LUA_PATH_5_5": "", "LUA_CPATH_5_5": ""},
                    )
                lines = proc.stdout.decode().splitlines()
                values = [line for line in lines if line.startswith(":")]
                trace = proc.stderr.decode().splitlines()
                allowed = api.OPS | {"T." + s for s in api.HELPERS}
                errors = [s for s in trace if s not in allowed]
                print(tag, key, "exit", proc.returncode, *values, *errors[:2])
                if proc.returncode or errors or not trace or len(values) != (1 if key == "fixed" else 8):
                    failed += 1
    return int(failed != 0)


if __name__ == "__main__":
    raise SystemExit(main())
