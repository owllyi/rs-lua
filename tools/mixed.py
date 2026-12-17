from paired import measure
cases = {name: [f"target/bc/{name}.luac", "host"] for name in ("p04", "p05", "p06", "p07")}
measure({"c": "target/bc/runtime-c", "rs": "target/bc/runtime-rs"},
        cases, "target/bc/mixed.csv")
