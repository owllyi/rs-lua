# 表与协程分项测量 / Tables and coroutines

运行时沿用 5a1aec8。两种 full 构建各通过 12 项主基准和 7 项专项的版本回退检查。主基准各有 6 项达到官方耗时的 1.10 倍以内。表字段调用和混合构造仍有较大差距。空协程的 PGO 表现接近官方，双向传值仍需优化。

Linux x86-64, Rust 1.100.1, stock Lua 5.5.1. Reused the ordinary and
JSON-trained PGO full binaries from 5a1aec8 (unchanged runtime).
Before is ordinary v0.1.1. Paired CPU time ratios over 12 rounds.
The host also ran a soak and some builds. Compare within a run.

| Case | Release / C | PGO / C |
|---|---:|---:|
| co_empty | 1.291 | 1.027 |
| co_wrapped | 1.330 | 1.068 |
| co_transfer | 1.743 | 1.308 |
| co_batch | 1.720 | 1.333 |
| reserve_record | 1.040 | 1.063 |
| mixed_alloc | 1.553 | 1.698 |
| field_calls | 2.089 | 2.161 |

The workloads differ in loop bodies and checks. Their ratios cannot isolate
the cost of a single instruction. Field calls include reads, writes and a
Lua function call. PGO mixed_alloc exceeded 1.05 times v0.1.1 in 8/12
rounds and 6/12 on repeat (median 1.129 and 1.046). Keep monitoring it.

## 未合入的实验 / Rejected experiments

- Skipping migration of empty hash slots in fresh constructors gave mixed_alloc
  ratios of 1.051 and 0.997 against the previous ordinary build. Incremental GC
  ratios were 0.943 and 0.958. The direct reservation case measured 1.013.
- Disabling inlining of findshort reduced text by 2,221 bytes but field_calls
  took 1.160 times the previous CPU time and coroutine took 1.143 times.

The experiment CSVs use the previous ordinary runtime as baseline.
Seeds 742, 743 and 744 correspond to skip-migration, skip-repeat and
no-inline. The main runs use seed 604, extras 745 and PGO repeat 746.

## 复核 / Recheck

Run from this folder. Add --require-c-target to enforce the C threshold.

```sh
for mode in release pgo; do
  python3 -B ../../../../tools/perf_gate.py "$mode-main.csv" "$mode-pipe.csv" \
    --extra "$mode.csv" --extra-cases co_empty co_wrapped co_transfer co_batch reserve_record mixed_alloc field_calls
done
```
