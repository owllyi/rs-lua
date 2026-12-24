# V6.19 SETI 直接写入实验

基线 2a5ed26，Linux x86-64，Rust 1.100.1，普通 release full，无 PGO。V6 使用 V6.18 同一文件。C 为官方 Lua 5.5.1。实验只在独立副本构建，未修改运行时分支代码。

## 机制

对照 ltable.h 的 luaH_fastseti，在 execute.rs 的 SETI 保留整数立即数。以 wrapping_sub(1) 处理零，索引不在数组中时回到原有 probe_set 和 finish_set。命中时检查空槽及 __newindex，复用含 GC 屏障的 write_array，不新增 unsafe 块。相对 C 仍存在未命中重复探测。本轮只量化已有键。

## 复现

在干净副本用 git apply 应用 seti.patch，运行 cargo build --offline --release --features full --bin lua。第二版在同一补丁基础上给 src/core/ltable.rs 的 write_array 加 #[inline(always)] 后重新构建。下列文件名用绝对路径替换。第二版在 inline 子目录运行，调整脚本相对路径。

- python3 timeprobe.py C V6 候选。每轮 160 万组，13 轮随机次序，校验末态，summary.txt 依次为 C、V6、候选的中位 ns。mix 每组含数组写、读、字段读、加法与字段写。
- python3 ../v618/trace.py luac C V6 候选，python3 dynamic.py luac C V6 候选。官方 luac 字节码，Callgrind 地址差分，方法同 V6.11。CSV 中 patch 为本轮候选。dynamic 使用值为 1 的局部变量作为键。
- 各解释器以 -E 分别运行 edge.lua 和 Lua 5.5.1 官方 nextvar.lua。

## 结果

|操作|C Ir|V6 Ir|直接写 Ir|直接写并内联 Ir|内联批次 C / V6 / 内联 ns|
|---|---:|---:|---:|---:|---|
|SETI|47|140|67|65|3.777 / 9.254 / 4.386|
|SETTABLE 整数|54|139|174|136|3.734 / 9.743 / 9.636|
|SETFIELD|73|210|218|204|5.067 / 16.171 / 14.308|
|GETI|36|61|62|61|3.046 / 5.037 / 4.592|
|GETFIELD|59|94|95|92|4.879 / 6.671 / 6.665|

SETI 消除 75 条，其中 33 来自不再经过 write_slot，42 来自 VM 函数自身（含内联逻辑）。显式栈寻址 23 降到 6。剩余 18 条按分类为栈寻址多 5、跳转多 4、其他内存类多 7、其余多 2。不能单凭这些计数判定寄存器溢出原因。

首次拆分后动态键回退 35 条，其中独立 write_array 占 26，VM 内多 9。强制内联后调用消失，VM 内由 115 降到 103，查槽仍为 33。说明同一个辅助函数的内联决策会改变相邻操作的成本。第二批 mix 从 39.860 降至 33.833 ns，C 为 17.713 ns。四端两项功能检查通过。两批运行条件与机器码布局未严格对齐，耗时只在批内比较。尚未验证 36 项、Windows 和三模式，不能据此合入。下一步测动态整数键复用相同数组入口，并检查实际业务中的两种写入频率。
