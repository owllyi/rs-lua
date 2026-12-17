"""Run each additional official-bytecode workload in an independent CSV."""
from paired import measure
import sys

for case in sys.argv[1:]:
    host = "meta" if case in {"p14", "p15", "p16"} else "host"
    measure({"c": "target/bc/runtime-c", "rs": "target/bc/runtime-rs"},
            {case: [f"target/bc/{case}.luac", host]}, f"target/bc/{case}.csv")
