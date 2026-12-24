# V6.2 整数查表的执行边界

基于 45764d0。Lua 5.5.1 lvm.c 的 OP_GETTABLE 明确先判断 ttisinteger，再走 luaV_fastgeti。保留这个判断。Rust 的 src/core/lvm/runtime/execute.rs 将五个读表操作合在一起，src/core/ltm.rs 通过 integer 和 probe 调用 luaH_getint。

## 四组普通 release full 构建

|改动|GETTABLE|ADD|FORLOOP|数组合计|P06 相对 control 两批|P06 相对 C 两批|
|---|---:|---:|---:|---:|---|---|
|官方 C|43|36|29|108|0.693 / 0.702|1 / 1|
|control 原实现|65|47|56|168|1 / 1|1.444 / 1.425|
|direct 展开 integer 中的 probe 闭包|65|47|56|168|1.171 / 1.140|1.670 / 1.682|
|cold 在 direct 上将 hash_integer 标冷且禁止内联|65|47|58|170|1.049 / 1.035|1.542 / 1.640|
|split 仅独立处理 GETTABLE|59|47|59|165|0.983 / 0.922|1.367 / 1.346|

四个 Rust 热路径均为零机器调用。direct 对整数命中没有可消除的调用，耗时上升的具体微架构原因未知。cold 也未减少命中指令，且哈希整数在稀疏表中未必冷。split 消除两次操作码比较和条件跳转，GETTABLE 条件跳转从 8 降到 6。每轮净省 3 条，P06 两批分别仅赢 6/12 和 9/12，P01 相对 control 为 0.986 和 1.008。暂不合入。

## 逐条核算剩余差距

按 paths.txt 中 split array GETTABLE 和相邻 v62-machine/paths.txt 中 lua array GETTABLE 的执行顺序，从 1 计数。分界取检查跟踪状态的第一条指令。属于动态轨迹分段，不代表各段独立耗时。

|段|Rust|C|差额|
|---|---:|---:|---:|
|操作数、查表、写回及转移|1–42|1–35|7|
|跟踪状态判断|43–47|36–37|3|
|取指、推进 PC 和保存|48–50|38–40|0|
|解码、范围判断与跳表|51–59|41–43|6|

Rust 在 51–54 提取并检查操作码范围，55–56 再提取，57–59 读取相对偏移并加基址跳转。C 直接以掩码结果索引绝对地址表。Rust 三个操作码在 control 和 split 各自共享完全相同的末尾 17 条。C 各操作码的尾部有差异，不能将 9 乘三来估算收益。另有 split 第 7–8、14–15 条把对象和键写到原生栈，命中路径也执行。不能据此认定全部栈访问都可删除。

下一实验优先验证公共解码能否只提取一次、在合法字节码入口建立范围保证，并保留非法操作码、hook、yield 恢复行为。其次验证只在 miss 时准备慢路径参数，重入前必须保存原始对象和键。两项均需分别看三个操作码与整轮耗时。

## 复核方式与限制

Linux x86-64，Rust 1.100.1，隔离源码副本仅保留 rlib 库类型。从仓库根执行本目录 variant.py，传入副本目录与表中构建名。使用 cargo build --release --features full --bin lua 后 strip，control 与上一轮 base 经相同 strip 后 SHA256 一致。四组以及官方 C 均通过 v62_alignment、v62_partition、v62_alloc、v6_chain_events 定向检查。未跑全套、Windows、PGO 或 0.1.1。

本目录 trace.py 沿用 tools/v62_trace.py 参数，针对这四个去符号构建按地址窗口识别间接跳转，换构建须重核窗口。control 五段统计与上一轮带符号版本一致。paths.txt 去除不可靠的符号注释。C 指令数沿用同哈希上一轮记录。计时另跑 tools/v62_native.py，CPU 2，两批各 12 轮随机顺序，共 240 条，逐次校验结果。report.py 传入本目录即可重算配对中位比。无硬件计数器证据。
