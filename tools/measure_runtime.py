import sys
from paired import measure

cases = {case: [f"target/bc/{case}.luac", "host"] for case in ("p01", "p02", "p03")}
mode = sys.argv[1] if len(sys.argv) > 1 else "rs"
measure({"c": "target/bc/runtime-c", "rs": f"target/bc/runtime-{mode}"},
        cases, f"target/bc/runtime-{mode}.csv")
