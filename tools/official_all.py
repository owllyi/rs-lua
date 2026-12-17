"""Unmodified Lua 5.5.1 all.lua with private T enabled on both temporary CLIs."""
import argparse
import os
from pathlib import Path
import subprocess
import sys
import tempfile

import official
import official_api as api

sys.path.insert(0, str(api.ROOT / "tests"))
import standalone


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("src", type=Path)
    p.add_argument("tests", type=Path)
    p.add_argument("rlib", type=Path, help="api-probe,gc-param-probe,reserved-global,proto-probe")
    args = p.parse_args()
    tests = api.ROOT / "tests/c"
    code = api.reviewed(args.tests / "ltests/ltests.c", api.DRIVER_SHA)
    header = api.reviewed(args.tests / "ltests/ltests.h", api.HEADER_SHA)
    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)
        (work / "api-driver.inc").write_text("".join(api.driver(
            code, extra=True, header=header, panic=True, allocator=True, memerr=True,
            private=True, full_api=True)), encoding="ascii")
        for filename, digest in (
            ("llex.c", "f24fe0ca1cd3c1050c8b229c26a4d31b4abd21bf3b352234efb6b0d7059e1c56"),
            ("lparser.c", "918436a59eb67e22e08cc0aede69926a9af9ee106c97ce6bd9568b05c728a8c6"),
            ("ldo.c", api.LDO_SHA),
            ("lopnames.h", "1e6c0113507fbcae4255281cce5bf32b589be49fd90d4a3dd3c31d15bb68d0eb"),
        ):
            (work / filename).write_bytes(official.checked_bytes(args.src / filename, digest))
        (work / "checkheap.c").write_text("#define LUAI_ASSERT\n" + "".join(
            code[1:30] + code[31:35] + code[286:710]), encoding="ascii")
        flags = "-Wl,--export-dynamic-symbol=lua*,--wrap=luaL_newstate"
        root = os.environ.get("BOOKWORM_ROOT")
        math = "-lm"
        if root:
            lib = Path(root).resolve() / "lib/x86_64-linux-gnu"
            loader = lib / "ld-linux-x86-64.so.2"
            (work / "libreadline.so").symlink_to(lib / "libreadline.so.8")
            paths = f"{work}:{lib}:{lib.parents[1] / 'usr/lib/x86_64-linux-gnu'}"
            math = lib / "libm.so.6"
        ok = True
        for name, inc in (("ref", args.src), ("rs", api.ROOT / "src/c_api/include")):
            exe = work / name
            build = ["cc", "-std=c11", "-O2", "-Wall", "-Wextra", "-Werror",
                     "-fno-strict-aliasing", "-DTEST_CLI", "-DWHOLE_API", "-DWHOLE_GC",
                     "-DWHOLE_GENGC", "-DWHOLE_ALL", "-I", work, "-I", inc]
            sources = [tests / f for f in ("official_api.c", "api_private.c",
                                           "param_probe.c", "all_listcode.c")]
            if name == "ref":
                subprocess.run([*build, "-DREFERENCE_PRIVATE", "-DREFERENCE_PARAMS",
                                "-DLUAI_MAXSTACK=68000", "-DLUA_COMPAT_GLOBAL=0", flags,
                                args.src / "lua.o", *sources, work / "checkheap.c", work / "llex.c",
                                work / "lparser.c", work / "ldo.c", args.src / "liblua.a",
                                math, "-ldl", "-o", exe], check=True)
            else:
                objects = []
                for source in sources:
                    obj = work / source.with_suffix(".o").name
                    subprocess.run([*build, "-c", source, "-o", obj], check=True)
                    objects.append(f"-Clink-arg={obj}")
                subprocess.run(["rustc", "--edition=2024", "-Cpanic=abort", "-Copt-level=3",
                                "--extern", f"rs_lua={args.rlib}", api.ROOT / "src/cli/lua.rs",
                                *objects, f"-Clink-arg={flags}", "-o", exe], check=True)
            if root:
                subprocess.run([os.environ.get("PATCHELF", "patchelf"), "--force-rpath",
                                "--set-rpath", paths, "--set-interpreter", loader, exe], check=True)
            passed = standalone.run(exe, args.tests, "all.lua", None, private_all=True)
            print(name, "all.lua with T", "PASS" if passed else "FAIL", flush=True)
            ok &= passed
    return int(not ok)


if __name__ == "__main__":
    raise SystemExit(main())
