# 更新记录 / Changelog

## 0.2.0-dev.1 · 开发中 / Unreleased

### V10 · 标准库优化 / Standard library optimizations

- 双接口构建为 `ipairs`、其迭代函数、`next`、`type` 和 `assert` 加入 Rust 直调，保留公开 C 函数身份和调用钩子。
- 对无元表且数组容量足够的表，优化跨表 `table.move` 和 `table.insert`、`table.remove` 的移位，保留 GC 写屏障。
- 当模式必须以指定字节起始时，`string.gsub` 跳过不可能匹配的位置。当前线程未安装钩子时，无参数的 `debug.gethook()` 直接返回 nil。
- Dual API builds call the Rust bodies of `ipairs`, its iterator, `next`, `type` and `assert` directly while preserving public C function identities and call hooks.
- Cross-table `table.move` and shifts in `table.insert` and `table.remove` use existing array storage when capacity permits and no metatables are present. Writes retain GC barriers.
- `string.gsub` skips impossible starts when the first literal byte is required. With no hook installed on the current thread, `debug.gethook()` without arguments returns nil immediately.

### V6 · 虚拟机 / Virtual machine

- V6 统一 VM 分派、调用帧与协程恢复路径。双接口模式保留 Rust 内置函数直调及外部回调保护。保留 `plain-dispatch` 构建选项，移除旧分派对比目标 `make compare-runtime`。
- V6 unifies VM dispatch, call frames and coroutine resumption. Dual API builds retain direct Rust built-ins and guarded foreign calls. The `plain-dispatch` feature remains accepted. The old `make compare-runtime` comparison target has been removed.

### 早期开发构建 / Earlier development builds

优化 `string.find` 对单个、非锚定字符集合的搜索。较长输入可以复用一次构建的字节查找表。涉及区域设置的字符类别仍由原匹配器处理。可通过 `tools/runtime_matrix.py` 的 `--cases byte_sets` 选项复测。

For longer inputs, `string.find` can build a byte lookup table once per search for a single unanchored bracket set. Locale-dependent classes still use the general matcher. Run `tools/runtime_matrix.py` with `--cases byte_sets` to measure this path.

- 优化短列表写入、数组标记、位运算和连续寄存器操作。复用部分 Lua 函数的返回路径，覆盖丢弃结果、补齐 nil 和开放返回。固定整数下标访问在数组未命中时回到常规表处理。新增可暂停元方法和返回值重叠测试。
- Improved short list writes, array marking, bit operations and register dispatch. Lua leaf calls can share result handling for discarded, padded and open returns. Fixed integer indices fall back to normal table handling on array misses. Added coverage for yielding metamethods and overlapping results.

[候选版评估与原始数据 / Candidate assessment and samples](docs/benchmarks/0.2.0/README.md)

## 0.1.1

本次补丁继续对标 Lua 5.5.1，保持现有 Rust API、C API 和字节码格式。

- 优化表构造时连续标量的写入。遇到需要垃圾回收的对象时，后续写入仍走完整的写屏障路径。GC 现在也会按组扫描 8 至 31 个元素的数组。
- 增加 Rust 错误对象释放、协程挂起与关闭、回调借用恢复和实例隔离测试。
- 对带调试信息和去除调试信息的字节码分别检查跨引擎加载和重新导出。长测校验器现在会拒绝非正数或非有限的内存基线。

Linux x86-64 上的标量数组构造测试有所改善，混合表和部分 GC 负载仍有小幅退化。此版本的 Windows 复测和连续 24 CPU 小时长测尚未完成。详见[验证范围](docs/validation.md)。

三种接口配置共通过 287 项 Cargo 测试。官方 `all.lua` 首次运行时，两端均在 `main.lua:584` 的中断测试中将子进程输出 `15` 读作进程号。原样重跑后，带测试驱动的 C Lua 和 rs-lua 均通过。

### English

This patch targets Lua 5.5.1 and keeps the existing Rust API, C API and bytecode format.

- Batch scalar writes in table constructors. The first collectable value and all subsequent writes retain the normal barrier checks. GC now scans array tags in groups for arrays of 8 to 31 elements too.
- Test Rust error object lifetimes, suspended coroutine cleanup, borrow recovery after callback errors and isolation between Lua states.
- Check cross-engine loading and re-export of both full and stripped bytecode. Reject nonpositive or nonfinite memory baselines in soak logs.

Linux x86-64 benchmarks improved for scalar array construction. Mixed tables and some GC workloads showed small regressions. Windows retesting and a continuous 24 CPU-hour soak remain pending for this version. See [validation details](docs/validation.md).

All 287 Cargo tests across three configurations passed. On the first official `all.lua` run both engines read the child output `15` as a process ID in the interrupt test at `main.lua:584`. Both instrumented interpreters passed on an unchanged rerun.

## 0.1.0

首次公开源码，提供 Rust API、C API 和双接口构建。

Initial public source snapshot with Rust, C and combined API builds.
