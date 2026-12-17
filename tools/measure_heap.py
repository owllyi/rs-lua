from paired import measure

cases = {"T-read":[4,4000000],"T-write":[5,4000000],"T-dense": [0, 2000000], "T-sparse": [1, 1500000],
         "M-intern": [2, 2000000], "M-cycle": [3, 400000]}
measure({"c": "target/host/heap-c", "rs": "target/host/heap-rs"},
        cases, "target/host/heap.csv")
