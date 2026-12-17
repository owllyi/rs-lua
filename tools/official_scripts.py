"""Complete original scripts with the reviewed private T driver active."""
from pathlib import Path
import argparse
import re
import tempfile

import official
import official_api as api


def test(host, name, source, helper, modules):
    result, status = official.invoke(host, name, source, helper, modules)
    if result is None:
        return None, [], status
    events = []

    def event(match):
        events.append(match[1].decode("ascii"))
        return b""

    result.stderr = re.sub(rb"@event (\w+(?:\.\w+)?)\n", event, result.stderr)
    out, status = official.validate(name, result)
    return out, events, status


# Count required T entries independently of matching stdout. Each pair
# must still agree on the full event order, including individual opcodes.
REQUIRED = {
    "events.lua": {"T.newuserdata": 3, "T.allocfailnext": 1},
    "strings.lua": {"T.testC": 9140, "T.externstr": 6, "T.externKstr": 2},
    "errors.lua": {"T.totalmem": 3, "T.testC": 4, "T.makeCfunc": 4},
    "coroutine.lua": {"T.testC": 13, "T.sethook": 10, "T.doremote": 4},
    "locals.lua": {"T.querytab": 1, "T.totalmem": 9, "T.makeCfunc": 4},
    "calls.lua": {"T.stacklevel": 193, "T.listk": 2},
    "attrib.lua": {"T.hash": 12},
    "sort.lua": {"T.querytab": 2},
    "nextvar.lua": {"T.querytab": 1136, "T.newuserdata": 2, "T.alloccount": 1058},
}


def checked_trace(name, trace):
    helpers = (api.HELPERS | api.STATE_HELPERS | api.EXTRA_HELPERS |
               api.ALLOCATOR_HELPERS | {"querytab", "hash", "listk", "stacklevel"})
    allowed = api.OPS | api.EXTRA_OPS | api.STATE_OPS | api.ALLOCATOR_OPS | {"T." + h for h in helpers}
    if set(trace) - allowed:
        raise ValueError(f"unrecognized events: {set(trace) - allowed}")
    for event, count in REQUIRED[name].items():
        if trace.count(event) != count:
            raise ValueError(f"expected {count} {event} calls")
    if name == "locals.lua":
        # Lines 129-146 retry insertions with increasing budgets. Each
        # attempt has an arm and a reset. Keep all subsequent OOM checks.
        i = trace.index("T.testC")
        if (trace[0] != "T.querytab" or i < 5 or (i - 1) % 2
                or set(trace[1:i]) != {"T.alloccount"} or trace[i:].count("T.alloccount") != 6):
            raise ValueError("invalid insertion retry or close sequence")
        return trace[i:]
    return trace


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("src", type=Path)
    parser.add_argument("tests", type=Path)
    parser.add_argument("library", type=Path)
    parser.add_argument("scripts", nargs="*")
    args = parser.parse_args()
    scripts = args.scripts or tuple(REQUIRED)
    if set(scripts) - REQUIRED.keys():
        parser.error("choose from " + ", ".join(REQUIRED))
    if len(set(scripts)) != len(scripts):
        parser.error("select each script only once")
    passed = 0
    api.TARGET.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=api.TARGET) as tmp:
        work = Path(tmp)
        c = api.reviewed(args.tests / "ltests/ltests.c", api.DRIVER_SHA)
        h = api.reviewed(args.tests / "ltests/ltests.h", api.HEADER_SHA)
        (work / "api-driver.inc").write_text("".join(
            api.driver(c, extra=True, header=h, allocator=True, private=True)), encoding="ascii")
        extra = ["-DWHOLE_SCRIPTS", api.ROOT / "tests/c/official.c", api.ROOT / "tests/c/api_private.c"]
        ref = api.build(work, "ref", args.src, args.src / "liblua.a", *extra, "-DREFERENCE_PRIVATE")
        rs = api.build(work, "rs", api.ROOT / "src/c_api/include", args.library, *extra)
        for name in scripts:
            source = official.reviewed(args.tests, name)
            helper = official.reviewed(args.tests, "tracegc.lua") if name == "locals.lua" else None
            modules = None
            if name == "attrib.lua":
                modules = {dest: official.checked_bytes(args.tests / "libs" / src, digest)
                           for src, (dest, digest) in official.MODULES.items()}
            left, a, cmsg = test(ref, name, source, helper, modules)
            right, b, rmsg = test(rs, name, source, helper, modules)
            try:
                if left is None or right is None:
                    raise ValueError(f"C: {cmsg}. Rust: {rmsg}")
                if left != right:
                    raise ValueError("script outputs differ")
                if checked_trace(name, a) != checked_trace(name, b):
                    raise ValueError("driver traces differ")
            except ValueError as exc:
                print(f"{name} FAIL. {exc}", flush=True)
            else:
                passed += 1
                print(f"{name} PASS. C {len(a)} events ({cmsg}), Rust {len(b)} events ({rmsg})", flush=True)
    print(f"{passed}/{len(scripts)} complete scripts passed with T enabled")
    return int(passed != len(scripts))


if __name__ == "__main__":
    raise SystemExit(main())
