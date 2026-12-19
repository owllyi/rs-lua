# JSON 事件拆分 / JSON event stages

对同一批 96 条固定事件分三次独立计时。events 每次解析输入，replay 在计时前解析一次，aggregate 进一步去掉结果集的编解码。三者均保留协程、聚合、排序与总额校验。aggregate 的输入表仍来自各库，表布局与存活对象可能不同。不能直接用两组中位数相减推算函数耗时。

Linux x86-64, stock Lua 5.5.1, Rust 1.100.1 full CLI binaries from the
previous report (runtime 78a8070). In the stage, fixed, split and pipeline
files, before = release and after = PGO. No v0.1.1 comparison here.
Run from the verified package directory with absolute paths:

```sh
LUA_BENCH_SCALE=3 python3 -B "$ROOT/tests/thirdparty/bench.py" "$C" "$RELEASE" "$PGO" --events
```

12 balanced rounds per job, process CPU time, 75 batches per round.
Each batch sums to 11118. Ratios below are paired medians relative to C.
The earlier two-stage runs used 25 and 75 batches. The original pipeline,
fixed and split controls use default counts. The standard gate is unchanged.

## 短键实验 / Rejected collision split

In collision.csv and collision-pipeline.csv only, before = release and
after = release with the first short-key node handled inline and remaining
links in a non-inlined helper. Seed 820 for the runtime matrix. Relative
times were 1.077 for reads, 1.025 for writes, 1.062 for inline projection
and 1.132 for field calls. JSON ranged from 0.903 to 1.114. These noisy
runs do not establish a consistent gain. No runtime change was retained.

## 分项耗时比 / Stage ratios

| Case | Release/C | PGO/C |
|---|---:|---:|
| dkjson/events | 1.310 | 1.093 |
| dkjson/replay | 1.383 | 1.143 |
| dkjson/aggregate | 1.581 | 1.306 |
| json.lua/events | 1.419 | 1.198 |
| json.lua/replay | 1.405 | 1.248 |
| json.lua/aggregate | 1.351 | 1.135 |
| lunajson/events | 1.344 | 1.092 |
| lunajson/replay | 1.401 | 1.155 |
| lunajson/aggregate | 1.742 | 1.386 |
| lua-cjson/events | 1.186 | 1.069 |
| lua-cjson/replay | 1.381 | 1.143 |
| lua-cjson/aggregate | 1.491 | 1.268 |

按绝对时间排序，优先分析 json.lua 的逐条解码。每轮 75 批的 events 中位数为 C 73.62 ms、普通版 99.61 ms、PGO 88.36 ms。aggregate 分别只有 3.34、4.36、3.96 ms。聚合虽然相对差距大，但单独优化它难以消除端到端差距。下一步应在固定输入上分别采样字符串扫描、函数调用和建表，再决定具体改动。
