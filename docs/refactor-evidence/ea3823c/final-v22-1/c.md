### CPU time (ms), medians and paired ratios
Regression if at least 10 of 12 paired rounds exceed 1.05× before. The 1.10× and 1.05× C targets are tracked separately.

Strict mode requires ≤1.10× C and the regression check.

| Case | C | Before | Rust | Rust/C | ≤1.10 | ≤1.05 | Rust/before | Slow | Gate |
|---|---:|---:|---:|---:|---|---|---:|---:|---|
| p01 | 97.111 | 0.037 | 0.038 | 0.0004 | yes | yes | 1.0000 | 4/12 | pass |
| p04 | 25.812 | 3.768 | 3.737 | 0.1462 | yes | yes | 0.9693 | 2/12 | pass |
| p05 | 49.947 | 0.011 | 0.011 | 0.0002 | yes | yes | 1.0000 | 4/12 | pass |
| p06 | 14.600 | 1.066 | 1.146 | 0.0719 | yes | yes | 1.0919 | 6/12 | pass |
| p07 | 61.528 | 0.011 | 0.011 | 0.0002 | yes | yes | 0.9167 | 3/12 | pass |
| gc_inc | 18.056 | 24.787 | 24.779 | 1.3516 | no | no | 0.9749 | 4/12 | FAIL |
| gc_gen | 29.654 | 30.205 | 31.794 | 1.0766 | yes | no | 1.0251 | 5/12 | pass |
| coroutine | 14.930 | 18.175 | 19.581 | 1.3280 | no | no | 1.0444 | 5/12 | FAIL |
| dkjson/pipeline | 20.975 | 29.555 | 27.663 | 1.3045 | no | no | 1.0170 | 4/12 | FAIL |
| json.lua/pipeline | 32.226 | 40.043 | 38.245 | 1.2910 | no | no | 0.9762 | 5/12 | FAIL |
| lunajson/pipeline | 12.985 | 19.941 | 19.779 | 1.4082 | no | no | 0.9734 | 4/12 | FAIL |
| lua-cjson/pipeline | 3.747 | 4.153 | 4.272 | 1.1519 | no | no | 1.0420 | 6/12 | FAIL |
