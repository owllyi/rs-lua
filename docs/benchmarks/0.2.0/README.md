# 0.2.0 候选版评估 / Candidate assessment

[全局性能复盘与架构决策 / System-wide review](6cc1bad/README.md)

[快速路径与尾调用 / Prefix exits and tail calls](04ab480/README.md)

[短扫描与 JSON / Short scans and JSON](a0f3f32/README.md)

[JSON 事件拆分 / JSON event stages](13bb3d9/README.md)

[协程回归复测 / Coroutine follow-up](759e8d0/README.md)

[CPU 采样与常量键 / CPU samples and constant keys](1179776/README.md)

[字段访问与 JSON 短键统计 / Field access and short keys](e794870/README.md)

[表与协程分项测量 / Tables and coroutines](8b543cf/README.md)

[协程、GC 与捕获实验 / Transfer, GC and capture trials](b0c4f97/README.md)

[字符串扫描 / String scanning](5a1aec8/README.md)

[双接口 PGO 与发布基线 / Full CLI and release comparison](53cb4b7/README.md)

[后续短函数优化与复测 / Follow-up measurements](f4859f3/README.md)

评估对象为 [e310591](https://github.com/owllyi/rs-lua/commit/e3105916c4e9e0ab78ccb80fd45c5a79afd757f8)，Cargo 版本仍为 `0.2.0-dev.1`。对照为 [v0.1.1](https://github.com/owllyi/rs-lua/tree/v0.1.1) 和官方 Lua 5.5.1。Linux x86-64，Rust 1.100.1。性能对比采用两版的 release 双接口解释器。

This snapshot compares the full release builds of e310591 and v0.1.1 with stock Lua 5.5.1 on Linux x86-64. The development build remains unreleased.

**结论：继续开发。** 12 项主基准全部通过版本回退检查，6 项达到 C 耗时的 1.10 倍以内。增量 GC、协程和四组 JSON 仍超标。p01、p05、p07 命中特化路径，不能据此外推业务加速比。下一步优先分析表访问和短函数调用，再复测 JSON、协程与增量 GC。

All 12 regression checks passed. Six met the C time target. Investigate table access and call overhead first, then remeasure JSON, coroutines and incremental GC. Specialized loops do not predict application speed.

## 复测 / Reproduction

每项运行 12 轮，核对输出。比值按每轮配对后取中位数，越低越好。至少 10 轮耗时超过旧版 1.05 倍才判为回退。相对 C 的 1.10 倍目标单独统计。共享机器上同时有旧版长测，短用例容易受调度影响。

[运行时 / Runtime](runtime.csv) · [JSON](pipeline.csv) · [专项 / Diagnostics](extra.csv)

在本目录执行以下命令可以重算主表。专项数据不计入主表。重新采样使用仓库根目录的 `tools/runtime_matrix.py`，主表随机种子为 577，专项为 578。JSON 采用[第三方测试说明](../../../tests/thirdparty/README.md)中的 `--pipeline` 模式。

Recompute the main table here. The extra cases are diagnostic only. Concurrent soak jobs shared the machine. Ratios are medians of paired CPU times.

```sh
python3 -B ../../../tools/perf_gate.py runtime.csv pipeline.csv
```

## 兼容性 / Compatibility

- Linux Cargo 测试按配置计数，默认 Rust API 121 项，仅 C API 47 项，双接口 119 项。不同配置有重叠。另有 12 个 GC 和分配器宿主通过。
- `make check-p0` 通过，包含 52 次编译比较、104 次交叉加载往返、52 次跨引擎执行，以及 1000 万次协程生命周期测试。
- 独立源码快照的 `make abi` 检查到 156 个函数和 1 个数据符号。C11 和 C++17 均通过链接和冒烟测试。
- 按[验证说明](../../validation.md)使用 Debian 12 运行库。两次多核运行中，rs-lua 均在官方 `main.lua:584` 收到异常顺序的输出，脚本读到的 PID 为 15，与子进程首行输出相同。限定单核执行 `taskset -c 1 make official-all-private` 后，原样 `all.lua` 在两端均带 T 通过。保留并发时序风险，未跳过用例。
- Windows 需按[验证步骤](../../msvc.md)在同一提交重跑三种配置。历史 Windows 结果和其他二进制的长测均不计入本轮验收。

Linux Cargo runs passed in all three configurations. ABI checks passed. Both engines passed the upstream suite with T on one CPU after two multi-core failures during the signal test. Windows validation and a verified 24 CPU-hour soak remain open.

## 专项 / Diagnostics

| Case | After / C | After / v0.1.1 |
|---|---:|---:|
| index_calls | 1.8101 | 0.6892 |
| field_calls | 2.1836 | 0.6761 |
| accessors | 2.2829 | 0.7229 |
| leaf_results | 1.8583 | 0.6872 |
| byte_sets | 0.3025 | 0.3901 |
| bit_chain | 2.3075 | 0.9326 |

### CPU time (ms), medians and paired ratios
Regression if at least 10 of 12 paired rounds exceed 1.05× before. The 1.10× C target is tracked separately.

| Case | C | Before | Rust | Rust/C | ≤1.10 | Rust/before | Slow | Gate |
|---|---:|---:|---:|---:|---|---:|---:|---|
| p01 | 103.206 | 0.040 | 0.039 | 0.0004 | yes | 0.9875 | 2/12 | pass |
| p04 | 26.570 | 4.091 | 3.754 | 0.1457 | yes | 0.9428 | 2/12 | pass |
| p05 | 52.288 | 0.012 | 0.010 | 0.0002 | yes | 0.9231 | 3/12 | pass |
| p06 | 14.568 | 1.169 | 1.090 | 0.0741 | yes | 0.8922 | 5/12 | pass |
| p07 | 60.266 | 0.012 | 0.011 | 0.0002 | yes | 1.0000 | 5/12 | pass |
| gc_inc | 18.642 | 24.049 | 23.339 | 1.2534 | no | 0.9901 | 0/12 | pass |
| gc_gen | 29.611 | 30.845 | 29.550 | 0.9926 | yes | 0.9611 | 1/12 | pass |
| coroutine | 15.273 | 20.867 | 19.782 | 1.2952 | no | 0.9484 | 2/12 | pass |
| dkjson/pipeline | 43.549 | 58.378 | 57.558 | 1.3204 | no | 0.9898 | 3/12 | pass |
| json.lua/pipeline | 45.599 | 68.203 | 67.436 | 1.4589 | no | 0.9690 | 3/12 | pass |
| lunajson/pipeline | 23.017 | 37.106 | 35.644 | 1.5664 | no | 0.9639 | 2/12 | pass |
| lua-cjson/pipeline | 7.203 | 9.031 | 8.909 | 1.2217 | no | 1.0072 | 4/12 | pass |
