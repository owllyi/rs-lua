from paired import measure
cases = {name: [f"target/bc/{name}.luac", "host"] for name in ("p08", "p09")}
measure({"c": "target/bc/runtime-c", "rs": "target/bc/runtime-rs"},
        cases, "target/bc/varargs.csv")
