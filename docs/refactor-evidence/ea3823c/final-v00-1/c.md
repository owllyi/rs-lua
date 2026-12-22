### CPU time (ms), medians and paired ratios
Regression if at least 10 of 12 paired rounds exceed 1.05× before. The 1.10× and 1.05× C targets are tracked separately.

Strict mode requires ≤1.10× C and the regression check.

| Case | C | Before | Rust | Rust/C | ≤1.10 | ≤1.05 | Rust/before | Slow | Gate |
|---|---:|---:|---:|---:|---|---|---:|---:|---|
| p01 | 100.355 | 0.037 | 0.037 | 0.0004 | yes | yes | 1.0000 | 4/12 | pass |
| p04 | 26.029 | 3.599 | 4.329 | 0.1654 | yes | yes | 1.1417 | 9/12 | pass |
| p05 | 51.012 | 0.011 | 0.011 | 0.0002 | yes | yes | 1.0000 | 5/12 | pass |
| p06 | 14.652 | 1.042 | 1.369 | 0.0898 | yes | yes | 1.3535 | 8/12 | pass |
| p07 | 63.755 | 0.011 | 0.011 | 0.0002 | yes | yes | 1.0909 | 7/12 | pass |
| gc_inc | 18.773 | 25.635 | 25.445 | 1.3630 | no | no | 0.9691 | 4/12 | FAIL |
| gc_gen | 29.372 | 31.635 | 33.186 | 1.1475 | no | no | 1.0742 | 7/12 | FAIL |
| coroutine | 15.649 | 20.856 | 19.012 | 1.2356 | no | no | 0.9137 | 0/12 | FAIL |
| dkjson/pipeline | 20.599 | 26.837 | 27.884 | 1.3128 | no | no | 1.0943 | 8/12 | FAIL |
| json.lua/pipeline | 23.052 | 31.432 | 32.026 | 1.3638 | no | no | 1.0163 | 3/12 | FAIL |
| lunajson/pipeline | 11.261 | 17.535 | 17.711 | 1.5436 | no | no | 1.0107 | 4/12 | FAIL |
| lua-cjson/pipeline | 3.585 | 4.367 | 4.479 | 1.2145 | no | no | 1.0331 | 5/12 | FAIL |
