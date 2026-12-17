"""Check stock and reserved-global builds with unmodified Lua 5.5.1 goto.lua."""
import argparse
from pathlib import Path
import subprocess
import tempfile

import official
import official_api as api


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("src", type=Path)
    p.add_argument("tests", type=Path)
    p.add_argument("default", type=Path, help="c-api static library with default grammar")
    p.add_argument("reserved", type=Path, help="static library built with reserved-global")
    args = p.parse_args()
    source = official.reviewed(args.tests, "goto.lua")
    c = api.reviewed(args.tests / "ltests/ltests.c", api.DRIVER_SHA)
    header = api.reviewed(args.tests / "ltests/ltests.h", api.HEADER_SHA)
    failed = False
    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)
        (work / "api-driver.inc").write_text("".join(api.driver(c, header=header)), encoding="ascii")
        sources = []
        for filename, digest in (
            ("llex.c", "f24fe0ca1cd3c1050c8b229c26a4d31b4abd21bf3b352234efb6b0d7059e1c56"),
            ("lparser.c", "918436a59eb67e22e08cc0aede69926a9af9ee106c97ce6bd9568b05c728a8c6"),
        ):
            path = work / filename
            path.write_bytes(official.checked_bytes(args.src / filename, digest))
            sources.append(path)
        for mode, lib in (("default", args.default), ("reserved-global", args.reserved)):
            results = []
            for engine in ("C", "Rust"):
                exe = work / engine
                inc = args.src if engine == "C" else api.ROOT / "src/c_api/include"
                library = args.src / "liblua.a" if engine == "C" else lib
                extra = []
                if mode == "reserved-global":
                    # Use the real private T and warning/allocator setup. The
                    # test switches its syntax assertion based on T's presence.
                    extra.extend(["-DTEST_CLI", "-Wl,--wrap=luaL_newstate",
                                  api.ROOT / "tests/c/official_api.c"])
                    if engine == "C":
                        extra.extend(["-DLUA_COMPAT_GLOBAL=0", *sources])
                subprocess.run(["cc", "-std=c11", "-O2", "-fno-strict-aliasing",
                                "-I", inc, "-I", work, api.ROOT / "tests/c/official.c",
                                *extra, library, "-ldl", "-lm", "-lpthread", "-o", exe], check=True)
                output, status = official.run(exe, "goto.lua", source, None, None)
                if output is None:
                    print(mode, engine, status)
                results.append(output)
            marker = b"('global' is not a reserved word)"
            ok = (results[0] is not None and results[0] == results[1]
                  and (marker in results[0]) == (mode == "default"))
            print(mode, "goto.lua", "PASS" if ok else "FAIL")
            failed |= not ok
    return int(failed)


if __name__ == "__main__":
    raise SystemExit(main())
