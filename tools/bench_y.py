"""Same callback, close and continuation workloads against two archives."""
from paired import measure

measure({"c": "target/host/ybench-c", "rs": "target/host/ybench-rs"}, {
    "Y-yieldk": [0, 300000], "Y-callk": [1, 100000],
    "Y-pcallk": [2, 100000], "Y-C-close": [3, 300000],
    "Y-Lua-close": [4, 300000], "Y-unwind": [5, 150000],
    "Y-handler": [6, 150000],
}, "target/host/y-timings.csv")
