# V6.2 公共分派对照实验

基于 312aabe，Linux x86-64，Rust 1.100.1，Lua 5.5.1。结论是保留原实现。两项改动在指令数上可以叠加，耗时上出现交互。整数累加四批同向，数组三批回退。未达到 1.10。

## 两个因素

- wide 在非法操作码 127 保持相同报错并加入 black_box，探测 128 项分派范围。仅作编译器实验。原路径 cmp + ja 变成 js。前面的 and al,0x7f 已清符号位，js 不会跳转，仍占一条指令。两次掩码仍在。没有删除非法字节码处理。
- byte 将隐藏但公开的 CLI_INTERRUPT 从 AtomicBool 换为 AtomicU8，写入 0/1，非零即中断。保留 Relaxed 和 swap。热路径 test + setne 变成 mov。类型变化可能影响外部 Rust 使用者，不能直接合入。
- bothflags 同时使用两项。条件跳转数均未下降。没有新增 unsafe。

更正之前的归因。src/core/lvm/runtime/execute.rs 第 110–148 行合并了 Hook、字节码校验和 CLI 中断。src/core/lvm/validate.rs 中 CHECKED 为 2。C 的 lvm.c 第 1191 行 vmfetch 只测 trap，lua.c 的 laction 收到信号后才安装 Hook。Rust 信号处理器不接触 VM 指针。不能把五条指令都归到 Hook，也不能据此删除中断轮询。

## 结果

各格耗时为四批相对原版 Rust 的配对中位比，越低越好。指令是共享字节码探针每轮动态计数。

|方案|累加指令|数组指令|累加耗时比|数组耗时比|
|---|---:|---:|---|---|
|C|65|108|见 CSV|见 CSV|
|base|103|168|1|1|
|wide|101|165|1.083 / 1.082 / 1.042 / 1.111|1.011 / 1.038 / 0.969 / 0.958|
|byte|101|165|1.006 / 1.029 / 1.008 / 1.057|1.009 / 1.084 / 1.074 / 1.037|
|bothflags|99|162|0.934 / 0.916 / 0.982 / 0.941|0.956 / 1.040 / 1.005 / 1.064|

组合相对 C 的累加为 1.167–1.278，数组为 1.390–1.467。按同轮配对后取中位数，不可直接除表中两列。没有硬件事件计数，无法把耗时变化归因于分支误预测或缓存。

## 剩余差距与下一步

按 paths.txt 和相邻 v62-machine/paths.txt 的 array FORLOOP 逐条划分。C 前 20 条完成循环主体和回跳，第 21 条读取 trap，末 8 条检查并分派。Rust base 前 39 条包含回跳和事件更新，末 17 条检查并分派。组合仍是前 39 条加末 15 条。因此 54 对 29 的差距中有 18 条落在循环主体和事件更新，7 条落在尾部。这是按执行位置归类，不能当成独立耗时。

下一步应固定原分派，研究 execute.rs 第 529–565 行。C 读步长标签和剩余计数，Rust 还验证计数与索引类型、检查跳转模式并合并事件位。先验证 Hook、调试写栈、异常恢复与外部字节码能否改变这些条件，再区分寄存器搬运与必需检查。拒绝无条件移除标签检查。

## 复核

隔离副本 rlib，cargo build --release --features full --bin lua。variant.py 参数为副本目录、wide 或 byte 或 bothflags。base 沿用同哈希原版。tools/v62_trace.py 使用官方 luac、Valgrind Lackey 和四个 Rust 二进制，C 轨迹来自同哈希 v62-machine。tools/v62_native.py 依次传 CPU 2、lua、base、wide、byte、bothflags，第二次 CPU 3 且随机种子由 6271/6272 改为 6331/6332。每批 12 轮，共 480 条。report.py 参数为本目录，可追加 repeat.csv 复算第二组。

五个宿主均运行 v62_alignment、v62_partition、v62_alloc、v6_chain_events、dispatch_edges、while_dispatch。四个 Rust 构建各通过 tests/interrupt.py 的 17 项。未完成全量官方套件、畸形字节码穷举、其他接口构建、Windows、PGO 或 0.1.1 对照。
