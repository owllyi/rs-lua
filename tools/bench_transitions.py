from paired import measure

# All modes use the same host, count, numeric loop and digest. Named pairs
# change one boundary while keeping the outer function and loop identical.
measure({"c": "target/host/ybench-c", "rs": "target/host/ybench-rs"}, {
    "Y-lua-leaf": [7, 150000], "Y-one-C": [8, 150000],
    "Y-one-yield": [9, 150000], "Y-sync-main": [10, 150000],
    "Y-sync-co": [11, 150000], "Y-callk-co": [1, 150000],
    "Y-sync-local": [12, 150000], "Y-callk-local": [13, 150000],
}, "target/host/transition-timings.csv")
