# V6 研究笔记 · 怎样减少 VM 检查并保留 Rust 的安全边界

## 结论

在本轮 Linux x86-64 普通 full 构建，Rust VM 的深调用和字段调用显著慢于 C Lua 5.5.1。承认当前差距与判断语言上限是两个问题。能证明省掉某些检查，也能证明只处理寄存器范围不够。建议下一次实验把代码发布、进入执行帧、执行、离开和恢复放在同一个设计中。**本次没有采用候选运行时。**

## 1. 当前每层 59 个条件跳转在做什么

对照 b3cf62c 的运行时代码、普通 release 603 的 Lackey 地址轨迹和 objdump。相同的 depth8 字节码每层经过 MOVE、GETUPVAL、CALL、RETURN1。表内列的是实际条件跳转次数，包含业务分支。编译器会合并源条件或用条件移动实现，不能把它们理解为 59 次 Rust 数组越界检查。

|执行段|动态条件跳转|判断内容与处理方式|
|---|---:|---|
|MOVE|2|A、B 对 slots 的检查，均来自手写的 reg 宏|
|GETUPVAL|3|目标寄存器 1，闭包捕获数量和非空 2。槽位与活的捕获对象分开处理|
|CALL|12|静态参数与结果跨度 1。其余含开放参数、结果编码、top、关闭链、开放上值、目标类别、栈容量、CI 是否存在与缺参|
|RETURN1|10|源寄存器 1。其余含变参、关闭、Hook、结果容量、复制、补空和外层返回|
|两次帧交接|16|每次检查 CI 非空、Lua 帧、闭包、PC 下界、上界、对齐、trap 和窗口，各 1|
|四次分派|16|每次分别判断 CLI 中断、trap、取指末址和操作码范围|

对应源码为 src/core/lvm/runtime/execute.rs 53–113、159–197、424–445，code.rs 14–47，src/core/ldo.rs 94、148、225–273、319 起，src/core/lfunc/closure.rs 23 起。五个静态判断对应条件跳转地址 b9a6d、b9a7e、b9da2、b962c、bd843。四次分派的跳转地址为 b869b、b86a6、b86b1、b86c5。地址只适用于该二进制。命令和数据见第 5 节。

官方 [lvm.c](https://www.lua.org/source/5.5/lvm.c.html) 的 vmfetch 处理 trap 后直接递增 PC，returning 从 CI 取回状态。[ldo.c](https://www.lua.org/source/5.5/ldo.c.html) 的 precall 仍要分辨目标与准备栈。[Lua 5.5 手册的 load](https://www.lua.org/manual/5.5/manual.html#pdf-load) 明确说明它不做二进制块一致性校验。我们的安全接口应继续对无效输入返回受控错误。需要学习的是 C 如何缩短状态的存活时间，同时在 Rust 端补足可验证的前置条件。

## 2. 网上找到的办法与适用边界

|做法|对 rs-lua 的判断|
|---|---|
|[Rust Performance Book](https://nnethercote.github.io/perf-book/bounds-checks.html) 建议使用切片、迭代器和范围断言，[标准库切片](https://doc.rust-lang.org/std/primitive.slice.html#method.first_chunk)支持固定长度借用|适合已知连续的调用参数、结果复制和循环控制槽。先证明整段有效，随后在短作用域内访问。Lua 源和目标可以重叠，不能伪造两个互斥的可变借用|
|[Rust 类型状态](https://doc.rust-lang.org/embedded-book/static-guarantees/zero-cost-abstractions.html) 和 [indexing 的作用域索引](https://docs.rs/indexing/latest/indexing/)|用私有构造器表达已验证状态。用不可混用的作用域标记把寄存器索引和对应窗口绑定。indexing 自述仍属实验，只借鉴机制。零大小标记本身不验证任意输入，也不会自动让 LLVM 删除检查|
|[wasmparser 的逐函数校验](https://docs.rs/wasmparser/latest/wasmparser/struct.FuncValidator.html)、[Pulley 的寄存器类型](https://docs.wasmtime.dev/api/src/pulley_interpreter/regs.rs.html)和[取指流](https://docs.wasmtime.dev/api/src/pulley_interpreter/decode.rs.html)|可借鉴验证者和消费者分工。Pulley 的无检查读取有明确 unsafe 前置条件。Lua 的可变窗口、Hook、协程和跳转语义须由本项目证明|
|[Rust 标准库指针失效约束](https://doc.rust-lang.org/std/vec/struct.Vec.html#method.as_mut_ptr)和[借用拆分](https://doc.rust-lang.org/nomicon/borrow-splitting.html)|栈扩容、调用宿主、Hook 和挂起前结束窗口借用，保存逻辑位置。恢复时从当前分配重新取得指针。不能持有覆盖整个栈的长期 &mut 引用|
|[assert_unchecked](https://doc.rust-lang.org/std/hint/fn.assert_unchecked.html) 和 [get_unchecked](https://doc.rust-lang.org/std/primitive.slice.html#method.get_unchecked)|错误前提会引入未定义行为，前者还可能变慢。不使用全局关闭检查、把所有 check 改为 debug_assert 或假定外部代码合法的做法|

### 可复现的纯安全 Rust 探针

[源码](../../tools/v6_bounds_probe.rs) 禁止 unsafe。rustc 1.100.1、-O、x86-64 下，动态切片加 u8 索引产生一次条件跳转并保留 panic_bounds_check。真实的 256 元素数组加 u8 索引没有越界分支。first_chunk 的三个连续读取只判断一次长度。两个动态索引取最大值后判断长度，只剩一个失败分支，仍有 cmp 和 cmova。以上都是单函数机器码，不代表整个 VM 的耗时。

不能直接把每帧当成 256 槽。实际窗口取决于原型，分配足够大也不能授权读取相邻帧。不能把上值、常量、寄存器和立即数统一当成合法的 u8 寄存器编号。

## 3. 运行时验证与取舍

本地研究分支 research/v6-operand-proof 的 53a4476 以 b3cf62c 为起点。将原型的每条指令校验抽成同一个 word 函数。自有指令流在发布时验证整个图，外部固定缓冲区取指后仍验证本次副本。静态寄存器和 CALL 等跨度在调试构建保留断言。CLOSE 允许的尾后位置、MMBIN 的上一条指令和 TFOR 的后续阶段保留专门检查。动态 top、结果容量、Hook、关闭链、上值和重新进入后的栈恢复没有删。

|深调用单层动态指令|原 V6|实验|变化|
|---|---:|---:|---:|
|MOVE|18|11|−7|
|GETUPVAL|23|19|−4|
|CALL|90|79|−11|
|RETURN1|48|50|+2|
|两次帧交接|76|74|−2|
|四次分派|80|96|+16|
|合计|335|329|−6|

静态检查少了五个条件跳转，外部缓冲区分流每次取指多一个，共四个。总条件跳转从 59 变成 58。公共分派还改变了数据搬运和解码，不能把多出的 16 条都算成那一个分支的直接代价。布局与寄存器使用也改变。两批独立 Callgrind 差分为 328.994 和 329.023。C 默认计算跳转为 183，C switch 为 210。按 183 算，剩余差距 146 条。即使按原地删去所有多出的比较和条件跳转来算，329 − (116 − 30) = 243。这个算式只描述当前分类，不预测重新编译的结果或耗时。

九条调用链中八条的动态指令下降，函数式查找后挂起反而从 3802.54 增至 3837.30。下表给出普通链接的同轮 CPU 耗时比中位数，两批各 12 轮，越低越好。

|场景|实验 / 原 V6|实验 / 冻结 V5|实验 / C|
|---|---|---|---|
|深调用|0.868 / 0.895|0.916 / 0.930|1.459 / 1.407|
|字段直接命中后调用 Lua|0.974 / 1.027|1.068 / 1.100|2.069 / 2.006|
|字段直接命中后调用内建函数|1.150 / 1.111|1.092 / 1.082|2.123 / 2.084|

第二批直接命中 Lua 有 10/12 轮比 V5 慢超过 5%。固定入口到 0x40010 和 0x40020 后，该场景相对原 V6 分别为 0.847 / 0.841 和 0.891 / 0.874，直接调用内建函数分别为 0.960 / 0.908 和 1.056 / 1.047。固定入口不等于固定所有机器指令或整个进程布局。不能把变化直接归因于某种缓存或分支事件。没有硬件 PMU 证据。

普通链接 960 次和固定入口 1440 次计时的结果检查通过。另有 20 组官方 luac 生成的字节码和 10 个 C 宿主与 C Lua 对照通过，固定缓冲区的借用、调试、分块、GC 和 OOM 用例通过。这不是官方全套、内存安全证明或完整的三接口回归。未测 PGO、Windows、ASan、长测及相对 0.1.1 的回退。候选没有达到 320 条和普通计时门槛，留在研究分支。版本、主分支和默认运行时均未更改。

## 4. 下一次应整体更换的边界

**目标是让同一个事实只在能够建立它的地方检查一次，并在事实可能失效时结束它的使用。** 先把下面三段连成一条执行链，再测整条链。类型名只表意，尚未实现。

1. **程序发布。** 文本、二进制、离线接口和嵌套原型统一经过校验器。只有它能创建只读的 VerifiedProto。操作码定义集中给出所读写的寄存器、立即数、上下界是否含末端、关联指令和合法后继。校验和执行共用定义。未通过证明的指令流继续走原有受检处理。外部固定缓冲区保留宿主契约和动态防护。先验证能否将其并入原有边界处理，不能以复制替代零拷贝承诺。
2. **进入与执行。** 安装帧时由同一处确定根、闭包、栈容量和初始 PC。生成只对这一次执行有效的窗口。公开给处理器的是由当前指令生成的寄存器操作数，不能把任意 usize 传给裸指针加法。短范围优先用安全切片。只有证明了原型身份、实际容量和索引范围时，才可在窗口内部用局部 unsafe。当前 604 仍靠宏和人工同步，尚未达到这条要求。PC 需要进一步验证顺序落空、双字指令、跳转、算术伴随指令、Hook 重放和挂起后的所有恢复位置。在有完整证明前保留取指末址检查。允许保存尾后 PC 不等于可以解引用它。
3. **失效和恢复。** 任何可能调用宿主、执行元方法、搬栈、触发 Hook、挂起或进入错误处理的操作先消费窗口。只留下原型关联、逻辑位置、结果契约和必须发布的状态。重入后重新获得栈地址和可能改变的函数槽。恢复由单一入口处理。不能把错误返回、Hook 前挂起和已生效的元方法重放成同一种状态。不能跨重入保存可变借用。CLI 中断和 Hook 精度保持。对于普通交接，把能从安装动作直接交付的事实传给执行器，避免写回再读取和重验。

**验收顺序**　先写负例，验证错帧索引和失效窗口无法被安全接口再次使用。再核对所有操作码与关联字、合法边界、外部输入、Hook 改写、栈迁移、OOM、关闭链、协程及调试恢复。然后核对三接口、官方套件、字节码互换和 ASan。性能同时观察单层 Ir、九条调用链、普通链接、两种布局及留出负载。普通构建目标先过 320，直接命中 Lua 和至少一项跨界情形均需两批各至少 10/12 轮更快且中位耗时比 V5 低至少 5%，其他场景不得稳定回退。最终约 200 条和每场景相对 C 耗时 ≤1.10、计划 ≤1.05 仍须各自实测。不能用 PGO 或长测抵消未达标项目。

## 5. 复核入口

- [按机器地址分段](v6-proof-map.csv) · [九条完整链指令数](v6-proof-chain.csv) · [普通耗时原始值](v6-proof-time.csv) · [普通汇总](v6-proof-summary.csv) · [布局耗时原始值](v6-proof-layout.csv) · [布局汇总](v6-proof-placement.csv)
- Linux x86-64，CPU 2，rustc 1.100.1，release full。c 使用 Lua 5.5.1 GCC -O2 计算跳转，v5 使用冻结版本，v6 为实验 603，proof 为 604。脚本标签后缀 16 或 32 表示入口放置偏移。构建与分段参见 [V6 前一轮](v6-factors.md) 和 [首组实验](v6-first-chain.md)。
- tools/v6_factor_time.py 增加 --group proof 和 --group layout。分别使用种子 6401、6402 与 6403、6404，先打乱十种场景，再打乱主机。用对应的 --group 参数运行 tools/v6_factor_report.py 即可从原始 CSV 重新生成汇总。
- 纯安全探针可用以下命令复查。

~~~sh
rustc --edition=2021 -O --crate-type lib --emit=obj tools/v6_bounds_probe.rs -o /tmp/v6_bounds_probe.o
objdump -drC -Mintel /tmp/v6_bounds_probe.o
python3 -B tools/v6_factor_report.py --group proof docs/base/v6-proof-time.csv
python3 -B tools/v6_factor_report.py --group layout docs/base/v6-proof-layout.csv
~~~
