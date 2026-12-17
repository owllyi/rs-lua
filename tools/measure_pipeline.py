from paired import measure

src = "tests/lua/f01-perf.lua"
bc = "target/bc/f01-perf.luac"
cases = {"text": [src, 0, 30000], "binary": [bc, 1, 60000],
         "call": [bc, 2, 900000], "text+call": [src, 3, 30000]}
measure({"c": "target/bc/pipeline-c", "rs": "target/bc/pipeline-rs"}, cases,
        "target/bc/pipeline.csv")
