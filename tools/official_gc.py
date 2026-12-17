"""Run unmodified Lua 5.5.1 gc.lua or gengc.lua with private T and verified collector probes."""
import argparse
import json
from pathlib import Path
import subprocess
import tempfile

import official
import official_api as api


CASE = "incremental-gc-with-private-T"


OUTPUT = (
    b"testing incremental garbage collection\nsteps\ncreating many objects\n"
    b"functions with errors\nlong strings\nclearing tables\nweak tables\n+\n"
    b"long list\nself-referenced threads\n+\nemergency collections\n"
    b"testing stack issues when calling finalizers\nOK\n>>> closing state <<<\n\n"
)


def trace(color_reads):
    # At line 626 the second operand is evaluated only for a black parent.
    return (
        ["T.gcstate"] * 3 +
        ["warn.control", "warn.control", "warn.message", "warn.control"] +
        ["T.newuserdata"] * 11 + ["warn.control", "warn.message", "warn.control"] +
        ["T.gcstate"] * 2 + ["T.gccolor"] * 2 + ["T.gcstate", "T.newuserdata"] +
        ["T.gcstate"] * 2 + ["T.gccolor"] * 3 + ["T.newuserdata"] * 2 +
        ["T.gccolor", "T.checkmemory", "T.gcstate", "T.gcstate"] +
        ["T.gccolor"] * color_reads + ["T.gcstate"] + ["T.totalmem"] * 9 +
        ["T.resetCI", "T.alloccount", "T.alloccount", "T.reallocstack",
         "resized", "T.alloccount", "T.alloccount"] +
        ["warn.control", "warn.message"] * 10
    )


def generational_trace():
    def ages(names):
        return ["T.gcage " + name for name in names.split()]

    barrier = ages("old touched1 new touched2 survival old old1")
    return (
        barrier + ages("old old0 old1 survival new old1") +
        ages("old touched1") + ["T.gccolor"] + ages("touched2") +
        ["T.gccolor", "T.gcage old", "T.newuserdata"] + barrier +
        (["T.codeparam"] + ["T.applyparam"] * 8) * 8
    )


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("src", type=Path)
    p.add_argument("tests", type=Path)
    p.add_argument("library", type=Path, help="static library with api-probe")
    p.add_argument("--generational", action="store_true", help="gengc.lua (also needs gc-param-probe)")
    args = p.parse_args()
    script, case = "gc.lua", CASE
    output, traces = OUTPUT, (trace(2), trace(3))
    if args.generational:
        script, case = "gengc.lua", "generational-gc-with-private-T"
        output = b"testing generational garbage collection\n+\ntesting stop-the-world collection\nOK\n"
        traces = (generational_trace(),)
    lua = official.reviewed(args.tests, script).decode("ascii")
    code = api.reviewed(args.tests / "ltests/ltests.c", api.DRIVER_SHA)
    header = api.reviewed(args.tests / "ltests/ltests.h", api.HEADER_SHA)
    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)
        with (work / "api-driver.inc").open("w", encoding="ascii") as out:
            out.write("#define STORED_WARNINGS 1\n")
            out.writelines(api.driver(code, header=header, allocator=True, private=True, full_api=True))
            out.write('static const struct script scripts[] = {\n')
            out.write(f'  {{"{case}", "@{script}", {json.dumps(lua)}}},\n')
            out.write('};\n')
        check = work / "checkheap.c"
        check.write_text("#define LUAI_ASSERT\n" + "".join(
            code[1:30] + code[31:35] + code[286:710]), encoding="ascii")
        common = ["-DWHOLE_API", "-DWHOLE_GC", api.ROOT / "tests/c/api_private.c"]
        reference = ["-DREFERENCE_PRIVATE", check]
        if args.generational:
            common.extend(["-DWHOLE_GENGC", api.ROOT / "tests/c/param_probe.c"])
            reference.append("-DREFERENCE_PARAMS")
        for name, include, library, extra in (
            ("official", args.src, args.src / "liblua.a", reference),
            ("rust", api.ROOT / "src/c_api/include", args.library, []),
        ):
            host = api.build(work, name, include, library, *common, *extra)
            result = subprocess.run([host, case], cwd=work, stdin=subprocess.DEVNULL,
                                    capture_output=True, timeout=60, preexec_fn=official.gc_limits,
                                    env={"LC_ALL": "C", "MEMLIMIT": str(160 << 20)})
            events = result.stderr.decode("ascii", "backslashreplace").splitlines()
            if result.returncode or result.stdout != output or events not in traces:
                raise SystemExit(f"{name} {script} FAIL exit {result.returncode}, "
                                 f"stdout {result.stdout[-500:]!r}, events {events[-110:]!r}")
            print(f"{name} {script} PASS ({len(events)} events)", flush=True)


if __name__ == "__main__":
    main()
