"""Additional T stress coverage. Keep separate from upstream excerpt counts."""
from collections import Counter
import json
from pathlib import Path
import sys
import tempfile

from official_api import DRIVER_SHA, ROOT, TARGET, build, driver, reviewed, run

src, tests = (Path(p).resolve() for p in sys.argv[1:])
source = (ROOT / "tests/t_stress.lua").read_text(encoding="ascii")
c = reviewed(tests / "ltests/ltests.c", DRIVER_SHA)
expected = Counter({"T.newuserdata": 1026, "T.ref": 1024, "T.getref": 1024, "T.unref": 1024})
with tempfile.TemporaryDirectory(dir=TARGET) as tmp:
    work = Path(tmp)
    with (work / "api-driver.inc").open("w", encoding="ascii") as out:
        out.writelines(driver(c))
        out.write('static const struct script scripts[] = {\n')
        out.write('  {"stress", "@t_stress.lua", ' + json.dumps(source) + '},\n};\n')
    traces = []
    for name, inc, lib in (("C", src, src / "liblua.a"),
                           ("Rust", ROOT / "src/c_api/include", TARGET / "release/librs_lua.a")):
        trace, reason = run(build(work, name, inc, lib), "stress", b"")
        if trace is None or Counter(trace) != expected:
            raise SystemExit(f"{name}: {reason}, counts={Counter(trace)}")
        traces.append(trace)
    if traces[0] != traces[1]:
        raise SystemExit("T helper order differs")
    print(f"T stress: {len(traces[0])} matching events in incremental and generational GC")
