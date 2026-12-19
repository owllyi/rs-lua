# 协程调用与缓存检查 / Coroutine call paths

字段键改动前的基线为 5a1aec8，随后采用 759e8d0 的运行时代码（2b993f9）。本轮保留字段键优化。对循环中只在一处调用的辅助函数强制内联，并在检查栈帧前先判断函数能否使用缓存。每次回调后仍重新读取函数，保留元方法、调试钩子和挂起恢复路径。

Linux x86-64, Rust 1.100.1, Lua 5.5.1, full CLI. Each timing CSV uses
12 paired CPU-time rounds. The C column is stock Lua. Ratios are
medians of within-round ratios. Samples are separate from timings.

- reproduction (801) compares 759e8d0 runtime to 5a1aec8.
- inline-only (802) and release (803) compare against 759e8d0.
  The first variant reduced coroutine time but increased incremental
  GC time by 7% in this run. Only the combined variant was retained
  for broader checks.
- early-overlap (804) compares the combined variant to 5a1aec8 during
  concurrent builds. It is included to show variability.
- The main and pipeline pairs compare against ordinary v0.1.1. Main
  seed 604. Direct pipeline comparisons use the previous same-mode
  binary. PGO uses the default full JSON training weights.

## CPU 采样 / Sampling

samples.csv uses the process CPU timer method in the previous report,
180 runs of the coroutine case per host. All results were 5000050000.
rs denotes 5a1aec8, new denotes the 759e8d0 runtime, ck the combined
candidate. The prefix and repeat_host include inlined work. No hardware
cache or branch counters were available. Sampling suggests where to
investigate but cannot prove why the previous compiler layout regressed.

The previous runtime recorded 39 of 987 samples in load_call_source,
and 16 across builtin_frame_available, cached_result and position_call.
The helper now compiles into repeat_host. No samples landed in those
three standalone functions in the candidate. The matching string and
require calls still use their existing safety checks.

## 结果 / Results (78a8070)

Paired median candidate / baseline CPU time. Lower is faster.
Early-repeat ran during PGO preparation. Early-isolated (807) and
release-isolated (808) ran sequentially after the builds finished.

| File | Baseline | coroutine | co_transfer | field_calls |
| --- | --- | ---: | ---: | ---: |
| early-repeat | 5a1aec8 | 1.027 | 0.939 | 0.995 |
| early-isolated | 5a1aec8 | 1.025 | 0.886 | 0.910 |
| release-isolated | 759e8d0 | 0.937 | 0.848 | 1.009 |
| pgo | 759e8d0 PGO | 0.961 | 0.902 | 1.002 |

普通构建协程主用例相对上一版两次均降低 6.3%，对更早基线仍有约 2.5% 差距。
字段调用对上一版变化很小，对早期基线的收益随负载波动。
独立字段调用仍耗时约为 C 的两倍，不能用主矩阵通过率代替专项结果。

Both main + pipeline matrices passed the v0.1.1 regression check.
Against the 1.10× C target, release passed 6/12 and PGO 8/12.
Incremental GC and three pure Lua JSON pipelines missed in both.
Release also missed coroutine and lua-cjson. Profile the common
table access path in JSON before changing dispatch again.

Linux checks included the three API configurations, Lua 5.5.1
all.lua with T, C host loop callbacks and resume tests. Windows
and a complete endurance run on this revision remain outstanding.
