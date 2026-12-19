# 字符串扫描 / String scanning

Linux x86-64 · Rust 1.100.1 · Lua 5.5.1 · full · 5a1aec8

扫描用例与同模式的 b0c8703 对比。主基准与 v0.1.1 普通版对比。两者都以官方 Lua 为第三端，报告 12 轮逐轮耗时比的中位数。共享环境中有并行构建和长测，微基准不能预测 JSON 或其他业务提速。

Scanner files compare against b0c8703 in the same build mode. Main and pipeline files use the ordinary v0.1.1 release as baseline. All runs include stock Lua. Ratios are medians of 12 paired CPU times. Concurrent builds and a soak shared the host. Scanner gains do not predict application speedups.

- `space_runs` combines a four-byte whitespace set with locale-aware `%s`.
- `range_scan` searches for the first non-digit with and without a delimiter.
- PGO uses `tools/pgo.sh` with `PGO_FEATURES=full`, a prepared `PGO_ROCKS` directory and default weights. Training is separate from the timed scans.
- `tools/runtime_matrix.py` uses seed 657 with `--cases space_runs range_scan` and seed 604 for the default matrix. Pipeline samples use `tests/thirdparty/bench.py --pipeline`.

## 复核 / Recheck

Run from this directory. The strict C threshold is independent of the regression check (at least 10 of 12 ratios above 1.05). Drop `--require-c-target` to check regressions alone.

```sh
python3 -B ../../../../tools/perf_gate.py --require-c-target release-main.csv release-pipeline.csv
python3 -B ../../../../tools/perf_gate.py --require-c-target pgo-main.csv pgo-pipeline.csv
```

## 配对耗时比 / Paired time ratios

| Case | Release / previous | PGO / previous PGO | Release / C | PGO / C |
|---|---:|---:|---:|---:|
| space_runs | 0.300 | 0.578 | 0.270 | 0.358 |
| range_scan | 0.928 | 1.011 | 0.171 | 0.161 |

空白扫描两种构建均有改善。反向范围查找只在普通构建中观察到收益，PGO 结果接近持平。两种构建在不同时间采样，不能直接比较绝对耗时。

Whitespace scanning improved in both configurations. Negated ranges improved in the ordinary build and were roughly flat under PGO. The two modes were sampled separately.

## 验证结果 / Validation

两种构建各通过 12/12 项版本回退检查，各有 6/12 项达到 C 的 1.10 倍目标。增量 GC、协程和四个 JSON 流水线仍超标。另与 b0c8703 直接对比，四个 JSON 流水线的耗时比在普通版为 0.961–1.020，PGO 为 0.989–1.005，未见一致收益。

Both builds passed all 12 regression checks and met the C threshold in six cases. Incremental GC, coroutines and four JSON pipelines missed the target. Separate comparisons with b0c8703 showed no consistent JSON pipeline gain. The fixed-input PGO lua-cjson sample was 1.080× its previous time and warrants a repeat.

三种 Cargo 配置通过 121、47、119 项测试。官方带 T 模块测试首次绑定单核时在 main.lua 第 573 行失败，PID 读成了子进程输出的 12。解除绑定后原样重跑，两端均通过。同提交 Windows 验证仍待完成。

The official suite with T passed on both interpreters on an unpinned retry after an initial single-core Ctrl+C ordering failure. Both full binaries matched the stock pattern output byte for byte. Windows validation for this revision remains open.
