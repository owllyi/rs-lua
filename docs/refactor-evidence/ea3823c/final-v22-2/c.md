### CPU time (ms), medians and paired ratios
Regression if at least 10 of 12 paired rounds exceed 1.05× before. The 1.10× and 1.05× C targets are tracked separately.

Strict mode requires ≤1.10× C and the regression check.

| Case | C | Before | Rust | Rust/C | ≤1.10 | ≤1.05 | Rust/before | Slow | Gate |
|---|---:|---:|---:|---:|---|---|---:|---:|---|
| p01 | 99.689 | 0.038 | 0.037 | 0.0004 | yes | yes | 1.0000 | 2/12 | pass |
| p04 | 25.811 | 3.699 | 3.593 | 0.1472 | yes | yes | 0.9800 | 4/12 | pass |
| p05 | 51.053 | 0.011 | 0.011 | 0.0002 | yes | yes | 1.0000 | 4/12 | pass |
| p06 | 14.645 | 1.048 | 1.146 | 0.0806 | yes | yes | 1.0529 | 6/12 | pass |
| p07 | 64.576 | 0.012 | 0.011 | 0.0002 | yes | yes | 0.9167 | 2/12 | pass |
| gc_inc | 19.079 | 25.892 | 25.407 | 1.3896 | no | no | 1.0045 | 1/12 | FAIL |
| gc_gen | 30.187 | 31.284 | 32.713 | 1.0781 | yes | no | 1.0284 | 4/12 | pass |
| coroutine | 16.328 | 17.844 | 19.492 | 1.2357 | no | no | 1.0578 | 8/12 | FAIL |
| dkjson/pipeline | 21.651 | 28.550 | 29.123 | 1.1854 | no | no | 0.9822 | 3/12 | FAIL |
| json.lua/pipeline | 24.548 | 35.071 | 38.549 | 1.3822 | no | no | 1.0672 | 7/12 | FAIL |
| lunajson/pipeline | 17.430 | 34.035 | 30.734 | 1.6356 | no | no | 0.9911 | 5/12 | FAIL |
| lua-cjson/pipeline | 3.963 | 4.855 | 4.425 | 1.2220 | no | no | 0.9333 | 5/12 | FAIL |
