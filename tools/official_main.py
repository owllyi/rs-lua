"""Run all of main.lua with upstream MEMLIMIT and warning handling on Linux."""
import argparse
from pathlib import Path
import subprocess
import sys
import tempfile

import official_api as api

sys.path.insert(0, str(api.ROOT / "tests"))
import standalone


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("src", type=Path, help="Lua 5.5.1 src with lua.o and liblua.a")
    p.add_argument("tests", type=Path)
    p.add_argument("rlib", type=Path, help="release/librs_lua.rlib built with c-api")
    args = p.parse_args()
    c = api.reviewed(args.tests / "ltests/ltests.c", api.DRIVER_SHA)
    header = api.reviewed(args.tests / "ltests/ltests.h", api.HEADER_SHA)
    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)
        (work / "api-driver.inc").write_text("".join(api.driver(c, header=header)), encoding="ascii")
        flags = "-Wl,--export-dynamic,--wrap=luaL_newstate"
        ok = True
        for name, inc in (("ref", args.src), ("rs", api.ROOT / "src/c_api/include")):
            obj, exe = work / "state.o", work / name
            subprocess.run(["cc", "-std=c11", "-O2", "-fno-strict-aliasing", "-DTEST_CLI",
                            "-I", inc, "-I", work, "-c", api.ROOT / "tests/c/official_api.c",
                            "-o", obj], check=True)
            if name == "ref":
                subprocess.run(["cc", flags, args.src / "lua.o", obj, args.src / "liblua.a",
                                "-lm", "-ldl", "-o", exe], check=True)
            else:
                subprocess.run(["rustc", "--edition=2024", "-Cpanic=abort", "-Copt-level=3",
                                "--extern", f"rs_lua={args.rlib}", api.ROOT / "src/cli/lua.rs",
                                f"-Clink-arg={obj}", f"-Clink-arg={flags}", "-o", exe], check=True)
            passed = standalone.run(exe, args.tests, "main.lua", None, debug_main=True)
            print(name, "main.lua with T", "PASS" if passed else "FAIL", flush=True)
            ok &= passed
    return int(not ok)


if __name__ == "__main__":
    raise SystemExit(main())
