# 8.2a · Rust 生成机器码的公开技术与反例清单

## 先检索再选题

每条路径只补查新增问题。先查 Rust Reference、标准库稳定性和 rustc 选项，再查对应 LLVM 版本的优化文档、rust-lang/rust 的 I-slow 回归、解释器实践与开源测量。中英文检索用「操作 + 硬件瓶颈 + Rust LLVM codegen」，再加 regression、missed optimization、unsound 或反例。写明原理、出处、适用前提、预期消失的指令、失败条件和项目验证状态。多个转载按一个来源计。只用公开原理，不上传项目代码到在线编译器，不移植第三方实现。覆盖范围为定向检索，不声称穷尽网络。

证据优先顺序为语言保证、当前工具链复现、公开经验、待证猜想。以下各行是备选，除明确给出结果外均未验证本 VM 收益。工具链、ABI 或热点变动时重新查证。只允许与 8.1 具体开销有联系的项进入 8.2b。

|方向|惯用法或特殊技巧|目标与否决条件|来源|
|---|---|---|---|
|R01|先缩短切片，一次检查后转定长数组，遍历用 chunks_exact 并处理尾部|消掉循环内越界分支。不能改变错误顺序，不能每步重建窗口|[边界检查](https://nnethercote.github.io/perf-book/bounds-checks.html)|
|R01、04|用有限标签、显式匹配或小范围整数让 LLVM 获得值域|看最终 cmp 和 panic 路径。枚举转整数并不保证消除检查|[回归 147831](https://github.com/rust-lang/rust/issues/147831)、[102303](https://github.com/rust-lang/rust/issues/102303)|
|R02、03|拆分字段借用、split_at_mut、缩短跨调用活跃范围|减少别名引起的重读。重入、内部可变性和重叠区间不能假定互斥|[LLVM 前端建议](https://llvm.org/docs/Frontend/PerformanceTips.html)、[切片](https://doc.rust-lang.org/std/primitive.slice.html)|
|R04|高熵廉价纯值选择尝试 select_unpredictable，偏斜输入保留分支|检查 cmov 与真实周期。两侧都会求值，不能提前触碰潜在无效地址|[标准库提示](https://doc.rust-lang.org/std/hint/fn.select_unpredictable.html)|
|R05、10|小标量返回、Option<NonZeroU32> 表达空槽、避免大聚合体跨调用|看隐藏返回空间和搬运。零若为有效哈希，不可直接当空标志。无保证的布局不用于 FFI|[NonZero](https://doc.rust-lang.org/std/num/struct.NonZero.html)、[LLVM](https://releases.llvm.org/23.1.0/docs/Frontend/PerformanceTips.html)|
|R06、07|把重型泛型主体抽成非泛型函数，薄包装内联，冷边用 cold_path 或 cold 函数|降低热代码字节数。内联可能增加寄存器压力，错误频繁时检查反转|[内联](https://nnethercote.github.io/perf-book/inlining.html)、[冷路径](https://doc.rust-lang.org/std/hint/fn.cold_path.html)|
|R08|循环显式传递状态，与尾位置调用对比|查 jmp、保存和栈增长。不能把普通尾调用优化当语义保证|[解释器经验](https://github.com/javerik/rust-lua/blob/790b7863a5458614b99c37a7963fa3cbc870f2c1/docs/performance.md)|
|R09、11|按需取标签与载荷，优先安全索引，避免 assert_unchecked 提示|需有独立证明。假设为假会导致未定义行为，不能用于外部字节码验证|[安全要求](https://doc.rust-lang.org/std/hint/fn.assert_unchecked.html)|
|R12|单独比较 Thin LTO、代码生成单元及目标 CPU|看最终链接产物，禁止把 native 专用构建收益算成便携版收益|[rustc](https://doc.rust-lang.org/rustc/codegen-options/)|
|跨项|把重复且稳定的计算前移到初始化，保留动态路径|对比省下的串行运算和新增表读、初始化、容量。只借鉴预处理思想|[解释器工程实践](https://blog.cloudflare.com/building-even-faster-interpreters-in-rust/)|

本机 Rust 1.100.1 stable 已用 rustc --edition 2024 --emit=metadata 逐项探测 std::hint。cold_path、select_unpredictable、assert_unchecked 可编译，likely 报 E0658。可编译不代表有效或安全。

## 本轮决策

选择 R01、R09、R11 的安全对照。type 在合法标签 0–8 返回有限字节串，但散列依赖每个 VM 的 seed。将固定名字的哈希值放入按种子初始化的纯整数数组，对比每次散列和带范围判断的安全索引。标签 2、7 都是 userdata。动态字节和未知标签走原路径。只缓存哈希，不缓存 GC 指针或槽位，查表、相等检查、白色对象恢复、分配失败处理必须共用。若安全版仍有多余检查，先看成本再讨论 unsafe。本轮不需要修改别名、函数边界、异常、尾调用或编译参数，R02–08、10、12 暂存。此方案只适用于同一 seed 有效期，改变 seed 必须同步更新。
