from paired import measure

modes = ["compact", "cached"]
cases = {f"{case}-{mode}": [f"target/bc/{case}.luac", mode] for case in ("p01", "p02", "p03") for mode in modes}
measure({"c": "target/bc/bench-c", "rs": "target/release/examples/bench_vm"},
        cases, "target/bc/timings.csv")
