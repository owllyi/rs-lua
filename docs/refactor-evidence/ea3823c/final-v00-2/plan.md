### CPU time (ms), medians and paired ratios
Regression if at least 10 of 12 paired rounds exceed 1.05× before. The 1.10× and 1.05× C targets are tracked separately.

Strict mode requires ≤1.05× C and the regression check.

| Case | C | Before | Rust | Rust/C | ≤1.10 | ≤1.05 | Rust/before | Slow | Gate |
|---|---:|---:|---:|---:|---|---|---:|---:|---|
| p01 | 107.494 | 0.037 | 0.037 | 0.0003 | yes | yes | 0.9868 | 3/12 | pass |
| p04 | 28.369 | 3.798 | 3.938 | 0.1326 | yes | yes | 1.0131 | 6/12 | pass |
| p05 | 53.170 | 0.011 | 0.011 | 0.0002 | yes | yes | 1.0000 | 3/12 | pass |
| p06 | 15.289 | 1.160 | 1.131 | 0.0735 | yes | yes | 0.9516 | 3/12 | pass |
| p07 | 62.837 | 0.011 | 0.011 | 0.0002 | yes | yes | 1.0455 | 6/12 | pass |
| gc_inc | 20.233 | 27.453 | 26.410 | 1.2854 | no | no | 0.9408 | 3/12 | FAIL |
| gc_gen | 30.656 | 31.858 | 35.517 | 1.1450 | no | no | 1.0904 | 7/12 | FAIL |
| coroutine | 16.180 | 22.625 | 19.849 | 1.2264 | no | no | 0.8528 | 2/12 | FAIL |
| dkjson/pipeline | 21.271 | 27.350 | 28.122 | 1.3495 | no | no | 0.9917 | 5/12 | FAIL |
| json.lua/pipeline | 24.093 | 31.724 | 32.144 | 1.3364 | no | no | 1.0224 | 5/12 | FAIL |
| lunajson/pipeline | 12.694 | 18.299 | 18.873 | 1.5856 | no | no | 1.0237 | 5/12 | FAIL |
| lua-cjson/pipeline | 4.035 | 4.754 | 4.850 | 1.1820 | no | no | 1.0845 | 7/12 | FAIL |
