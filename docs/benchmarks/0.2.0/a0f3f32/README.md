# 短扫描与 JSON / Short scans and JSON

Linux x86-64, Rust 1.100.1 full CLI, Lua 5.5.1. Runtime unchanged from
78a8070. ck2 = ordinary release, ckp = PGO. All timing files have 12
rounds per case, separate from profiling.

## 采样 / Sampling

The json.lua events workload from the preceding report ran 4200 times
after warmup. Each run checked 11118. Linux profil sampled executable
PCs into eight-byte bins. Symbol groups use addr2line function prefixes,
including inlined work and similarly named helpers. Relative shares are
approximate. The two totals cannot be compared as a speed measurement.
Prefix and dispatch groups account for 728/967 ordinary and 360/410 PGO
samples. A missing standalone function can simply mean it was inlined.

## 已撤回实验 / Rejected trials

jx1–3 compare ordinary candidates to ck2. Each pair of numbers below
is the median within-round candidate/before ratio for json.lua fixed
events and the original pipeline respectively.

- jx1 forced cached_string inlining (0.995, 1.049).
- jx2 used table_key for the SELF constant (1.025, 0.989).
- jx3 shared a checked integer loop initializer, reused prefix operands
  and bypassed division for unit strides (1.047, 0.960). Seed 832 in
  jx3.csv. Short scans took 0.971× but incremental GC took 1.054×.
  Six of twelve GC rounds exceeded 1.05×. This is a warning, below
  the ten-round regression threshold.

jx-control.csv compares stock, ck2 and ckp (seed 831). Method vs bound
median CPU times were 52.475 vs 42.975 ms in C, 55.933 vs 47.142 ms
in release and 45.159 vs 40.487 ms in PGO. Both cases return 900000.
Binding changes the bytecode as well as lookup, so these differences
cannot be assigned to a single instruction.

## 验收 / Gates

jx-{ck2,ckp}-main and -pipe compare each current build against ordinary
v0.1.1 (main seed 833). Run tools/perf_gate.py with the matching pair.
Both passed the regression rule. The independent 1.10× stock target
passed 7/12 and 8/12 respectively. No runtime improvement is claimed.

普通版 lua-cjson 首轮相对 0.1.1 为 1.272×，9/12 轮慢于 1.05×。
jx-repeat.csv 使用三倍工作量复测，结果为 0.988×，相对 C 为 1.200×。
波动尚未解释，不能据此确认稳定达标。下一步应按执行指令和回退原因拆分
VM 样本，优先分析短调用进入通用分派的原因。当前版本缺 Windows 和完整长测。
