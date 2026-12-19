# 53cb4b7 · 表访问与 PGO / Table access and PGO

本次比较 Linux x86-64 的双接口 CLI，使用 Rust 1.100.1 和官方 Lua 5.5.1。普通构建与 PGO 构建分开报告。训练包括独立数组扫描、标准库调用以及两个 JSON 库，未运行评估用的 pipeline.lua。dkjson 和 lunajson 同时出现在训练和评估中。

The regular and profile-guided CLIs use the same VM source. Training records are separate from the measured pipeline. The two workloads share dkjson and lunajson. Numbers below apply to the CLI, with no claim about embedded hosts or Windows.

## 复测 / Reproduction

从该目录运行下列命令。前两组以 aa7c9a8 的普通双接口运行时为基准。最后一组以 v0.1.1 为基准。各组均为 12 轮，取每轮 CPU 耗时比的中位数。前两组采样期间有其他编译或测试任务，不能直接将不同组的绝对耗时相除。

```bash
python3 -B ../../../../tools/perf_gate.py standard-main.csv standard-pipe.csv
python3 -B ../../../../tools/perf_gate.py pgo-main.csv pgo-pipe.csv
python3 -B ../../../../tools/perf_gate.py --require-c-target release-main.csv release-pipe.csv
```

默认规则要求每项少于 10 轮超过旧版的 1.05 倍。严格模式还要求每项配对耗时比中位数不超过官方 C 的 1.10 倍。任一条件不满足都会以非零状态退出。

For a new run, follow the [training instructions](../../../../tests/thirdparty/README.md#pgo) with the full build. Use the runtime matrix with seed 602 for the first two comparisons and 604 for the release comparison. Use the third-party benchmark with `--pipeline` for JSON. The strict check returns a nonzero status if either requirement fails.

## 发布基线 / Release comparison

对比 v0.1.1 普通 release 与本轮双接口 PGO，12 项未触发版本回退。7 项满足 C 目标。增量 GC 和四组 JSON 仍超标。两版编译方式不同，结果包含编译优化收益。普通构建相对上轮的 JSON 配对中位数慢 1.5% 到 3.5%。不把 PGO 的收益归给默认构建。整数特化用例不代表应用整体表现。

The strict check failed for incremental GC and four JSON pipelines. The comparison includes compiler profile effects. The ordinary build alone did not improve JSON. The short integer cases use specialized paths and do not predict application throughput.

### CPU time (ms), medians and paired ratios
Regression if at least 10 of 12 paired rounds exceed 1.05× before. The 1.10× C target is tracked separately.

Strict mode requires both the C target and the regression check.

| Case | C | Before | Rust | Rust/C | ≤1.10 | Rust/before | Slow | Gate |
|---|---:|---:|---:|---:|---|---:|---:|---|
| p01 | 136.600 | 0.056 | 0.057 | 0.0004 | yes | 1.0088 | 3/12 | pass |
| p04 | 26.218 | 3.763 | 3.959 | 0.1494 | yes | 1.0296 | 5/12 | pass |
| p05 | 53.592 | 0.011 | 0.011 | 0.0002 | yes | 1.0000 | 3/12 | pass |
| p06 | 16.154 | 1.111 | 1.101 | 0.0711 | yes | 0.9335 | 3/12 | pass |
| p07 | 64.814 | 0.012 | 0.011 | 0.0002 | yes | 1.0000 | 3/12 | pass |
| gc_inc | 20.108 | 26.757 | 22.930 | 1.1608 | no | 0.8589 | 0/12 | FAIL |
| gc_gen | 30.794 | 32.845 | 30.425 | 0.9500 | yes | 0.9333 | 1/12 | pass |
| coroutine | 16.151 | 21.869 | 16.441 | 1.0256 | yes | 0.7555 | 0/12 | pass |
| dkjson/pipeline | 20.917 | 27.150 | 24.758 | 1.1823 | no | 0.8984 | 0/12 | FAIL |
| json.lua/pipeline | 22.822 | 32.205 | 29.325 | 1.2920 | no | 0.9147 | 1/12 | FAIL |
| lunajson/pipeline | 11.809 | 16.810 | 15.451 | 1.3308 | no | 0.9342 | 1/12 | FAIL |
| lua-cjson/pipeline | 3.514 | 4.558 | 4.248 | 1.2318 | no | 0.9787 | 2/12 | FAIL |

## 验证范围 / Validation scope

- 三种 Cargo 配置分别通过 121、47、119 项，包含重复覆盖。Linux C ABI 检查覆盖 156 个函数和 1 个数据符号。仅 C API 构建完成 P0 回归，包含 1000 万次协程生命周期测试、52 次编译对照及 104 次交叉加载。
- 官方原样 all.lua 由独立的私有探针配置执行，官方和 Rust 两端均通过。双接口 PGO 解释器另行通过 36 个第三方包、16 项中断测试和增量、分代两种稳定性测试。
- 此次评估未获得同版本 Windows 结果或完整 24 CPU 小时日志。此前不同构建的长测不能相加。小数组固定长度清零的额外实验没有稳定收益，未合入。

Cargo tests and private test probes ran separately from the PGO executable. The latter passed 36 package checks, 16 interrupt checks and short stability checks in both GC modes. Windows and a complete single-process soak remain unverified for this revision.
