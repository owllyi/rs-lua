# 协程、GC 与捕获实验 / Transfer, GC and capture trials

三个独立候选均已撤回。保留专项测试和性能检查。下列数据只代表实验版本。

Three independent experiments against the runtime at d7e4894. None shipped.
The tests and the optional performance checks remain. Linux x86-64,
Rust 1.100.1, full release, stock Lua 5.5.1. Each ratio is the median of
12 paired CPU times. Shared host with concurrent builds and a soak.
Targeted runs used runtime_matrix.py seed 701 and repeats used 702.

| Experiment | Case | Trial / previous | Repeat |
|---|---|---:|---:|
| Inline move_values and branch on one value | coroutine | 0.981 | 1.014 |
| Same | co_transfer | 0.997 | 0.988 |
| Same | co_batch | 0.980 | 0.942 |
| Check the collectable bits of two remaining tags together | gc_inc | 1.017 | — |
| Same | gc_gen | 1.006 | — |
| Same | gc_pairs | 1.023 | — |
| Same | gc_mixed | 1.084 | — |
| Scan simple ranges directly before recursive backtracking | capture_range | 0.684 | 0.651 |
| Same | space_runs | 1.193 | 1.075 |
| Same | range_scan | 0.927 | — |

单值传递未稳定获益。双元素数组特化拖慢混合引用扫描。范围捕获加速，但空白扫描首轮有 11/12 次超过前版耗时的 1.05 倍，复测为 8/12 次。原因尚未确认。

Only the range candidate went through the full matrix. Main and pipeline
files compare with ordinary v0.1.1. Scanner files compare with d7e4894
in the same build mode. PGO used full features and default JSON training
weights. The C target is independent of regressions.

PGO 的捕获、空白和反向范围耗时比分别为 0.812、0.995、0.966。普通版和 PGO 各通过 12 项主基准版本回退检查，其中分别有 5 项和 8 项达到官方 Lua 耗时的 1.10 倍以内。不同构建分时采样。

Both candidates passed the 12 main regression checks. The ordinary build
met the C target in five cases and PGO in eight. These runs were sampled
separately. Recheck from this directory with the command below. The ordinary
run should fail the additional whitespace check. Add --require-c-target
to also enforce the C threshold.

```sh
for mode in release pgo; do
  python3 -B ../../../../tools/perf_gate.py "$mode-main.csv" "$mode-pipeline.csv" \
    --extra "$mode-scan.csv" --extra-cases capture_range space_runs range_scan
done
```
