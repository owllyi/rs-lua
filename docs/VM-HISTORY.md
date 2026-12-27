# rs-lua 性能优化总目录与复盘 · V6 至 V9.7

截至 `d013f51`，性能开发暂停。共索引 194 个不同提交和 112 份档案，提交数不等于实验轮数。导航：[版本总表](#版本总表) · [重复研究](#重复研究) · [复盘](#复盘) · [V6 证据](#v6-证据) · [V7 至 V9 证据](#v7-至-v9-证据) · [逐提交索引](#逐提交索引)

## 版本总表

**V6 有交付。V7 到 V9.7 没有交付新的运行时提速。** 对比公开 main 的 `bfa9abc` 与研究分支 `d013f51`，`git diff bfa9abc d013f51 -- src` 为空。期间 40 个提交保存了方案、测量工具、验证和否决记录。候选在独立副本里运行。不能把这些提交或微测降幅累计成用户能获得的加速。

|阶段|尝试与结论|结果去向|
|---|---|---|
|V6 初期|统一取指、帧归属、返回、寄存器窗口和跨边界恢复。对 lookup、cursor、boundary 分别撤销，并验证外部字节码与 Hook|形成后续基线；各实验取舍见下方原档|
|V6.1、6.2|协程交接与重入，分离 JSON、表增长、数值循环、布局和整数查表|协程交接有实际实现；6.2 各试验不可当作累积收益|
|V6.5～6.7|整数批量归约撤回；加入跨业务套件，复测数组特化和写入保护|保留延迟保护及通用写入内联，未选数组特化。先合测试集 5a6f6dc，后由 d3b47e5 集成运行时|
|V6.8～6.37|递归与回调、分派、表、迭代器、布局和覆盖|研究分支继续推进，main 选用的是 V6.7 集成线|
|V7 P0～P1.5|三方解释器、分层归因、双因素与节点重排。组合六组慢 2.19%～5.29%|P1.5 停止。公开脚本和自有负载的排名不能互换|
|V8 初版|硬件假设、Rust 写法、字符串哈希复用、固定布局、相位扫描和三方成本拆分|缓存或短键局部有效，其他场景回退|
|V8 重订 R0～R2|重复检查预算中位数仅 0.28%，交接可零成本，复制分派后调用膨胀|R2 停止，未执行 R3|
|V9.0～1d|自然容量、主动预留、指针和固定窗口、尾跳、完整流、Lua 调用|自然分派样本无一满足 256 槽。尾跳成立，七操作混合接入却慢 9.89%|
|V9 P0、9.2～9.3|取指与解码、地址表、固定热点块与中断轮询位置|移动 16 字节即可反转矩阵排名。硬件根因未证实|
|V9.4～9.7|同字节码分解业务，迭代恢复，字段和数组写，组合及内联边界|保留证据，候选都未进入运行时|

[主线说明](../README.md) 记录的 Linux 配对结果为 V6 集成版耗时 1.348× C，比旧 main 少 10.4%，仍有模板和战斗退化。按这一口径，达到 1.10× 还需降低约 18.4% 的总耗时，达到 1.05× 需约 22.1%。这些是版本目标，较小且可靠的正收益同样值得保留。V9.6 的 1.3390 与 V9.7 的 1.3071 均为各轮对照组，不能相减宣称提速。

## 重复研究

|同一问题|早期记录|后来补足的证据|仍未解决|
|---|---|---|---|
|表写入牵连其他操作码|V6.12～16、6.18～6.31|V8 cost，V9.5～7。前置字段写 270→175 条，数组变慢。统一入口使数组 199→165 条，字段回到 243 条|缺少在同一二进制保住两者且不损害读、矩阵和订单的实现|
|通用调用固定成本|V6.8～9、6.30、6.33～37|V9.1d、9.5～6。内建迭代 699→676，C 338。重复验证只消去差额的 6.4%|调用准备、保护、返回占原差额约 54%，不等于这些成本全可删除|
|取指和布局|V6.2、6.13～16、6.29、6.37|V7 P1.3～5、V8 phase、V9.2～3。相同逻辑的地址变更足以反转排序|未能分清前端取指、预测、寄存器与缓存各自贡献|
|组合是否相互抵消|V6 撤销对照|V7 组合、V8 R2、V9.6 两因素。字段单项综合少 1.21%，组合仅少 0.16%|只排除了已测组合，不能断言所有组合都无效|

## 复盘

1. **研究方向反复回到已知结论。** V6.28 已试过选择性分离写入。V9.7 增加了强制提交内联对照，排除了“恢复数组内联就足够”。新证据有价值，但我们在重启课题前没有要求写清前次失败条件和本次能改变它的机制，导致多次重新归因。
2. **把局部可省成本当成了全局机会。** 在短键命中、固定窗口回放和单独尾跳上看到潜力后，才核对真实覆盖、重入及交接频率。V8 R0 已经量出极小预算。此类结论应直接限制后续投入。模拟热点 Ir 也不能替代整机时间。
3. **对照方法滞后于已知风险。** V8 已确认布局敏感，V9.6、V9.7 仍用了单布局筛选。可以据此拒收有明显回退风险的构建，却不能据此认定方案必然慢。V9.7 两个 CPU 分组的综合方向相反，订单与矩阵加长复测却都退化。混合报告这两类证据会误导决策。
4. **停止规则按阶段执行，没按问题累计。** P1.5、R2、Handler 都停了，换代后相似假设仍可重开。问题也没有被归因到 Rust 语言本身。现有数据只能证明特定实现、编译和负载的组合结果。没有可用的硬件计数，无法断言某一种微架构事件是主因。

**暂停时的决定**　不继续调内联或扫描偏移。不把未达 1.10× 作为否决理由。若日后恢复，每个问题只维护一条记录，列出旧证据、本次新变量、可影响的业务时间上限和反例。先用未改逻辑的重复构建量出波动，再看同布局配对和跨布局方向，单列最差业务。连续两次未改变决定就关闭该问题，除非有新证据。只有可复现、无明显关键回退且通过兼容性检查的候选才计作交付。

## V6 证据

以下按原始档案名保留编号，早期实验 610、613、629 与后来的 V6.10、V6.13、V6.29 分属两套记录。未见独立标题的编号不补造轮次。V6 的设计和结果留在 research/v65-fusion 快照，点击题名查看原文。

- `special-optimizations.md` [rs-lua 特殊优化索引与复测手册](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/special-optimizations.md)
- `v6-activation/README.md` [V6 · 把新帧安装与旧帧恢复分开](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v6-activation/README.md)
- `v6-continuation/README.md` [V6 · 从返回地址到下一条指令](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v6-continuation/README.md)
- `v6-dependencies/README.md` [V6 实验 621–624 · 取指、控制转移和返回协议](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v6-dependencies/README.md)
- `v6-factors.md` [V6 性能差距来自哪里](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v6-factors.md)
- `v6-first-chain.md` [V6 第一组统一执行链实验](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v6-first-chain.md)
- `v6-frame-contract.md` [下一轮 VM 设计与验收](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v6-frame-contract.md)
- `v6-frames/README.md` [V6 实现验证 · 从加载到调用帧恢复](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v6-frames/README.md)
- `v6-proof.md` [V6 研究笔记 · 怎样减少 VM 检查并保留 Rust 的安全边界](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v6-proof.md)
- `v6-return/611.md` [V6 · 控制流验证与返回交接联测](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v6-return/611.md)
- `v6-return/README.md` [V6 研究记录 · 返回、交接与下一次取指](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v6-return/README.md)
- `v6-system.md` [V6 整体方案 · 以 CPU 执行成本为约束](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v6-system.md)
- `workloads/README.md` [独立 Lua 5.5 综合负载首轮评估](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/workloads/README.md)
- `zen3-windows/README.md` [rs-lua Windows 性能实验交接书 · AMD Ryzen 7 5800](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/zen3-windows/README.md)
- `v61-coroutine-boundary.md` [V6.1 协程调用边界整体重构](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v61-coroutine-boundary.md)
- `v61-yield/README.md` [V6.1 实验记录与复算说明](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v61-yield/README.md)
- `v61-yield/REPORT.md` [rs-lua V6.1 实验结论与下一步](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v61-yield/REPORT.md)
- `v62-align/README.md` [V6.2 对照官方 Lua 5.5.1 的热点审查](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v62-align/README.md)
- `v62-blocks/README.md` [V6.2 固定入口的热路径布局实验](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v62-blocks/README.md)
- `v62-boundary/README.md` [V6.2 整数查表的执行边界](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v62-boundary/README.md)
- `v62-cost/README.md` [V6.2 首轮归因与下一次设计判断](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v62-cost/README.md)
- `v62-dispatch/README.md` [V6.2 公共分派对照实验](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v62-dispatch/README.md)
- `v62-float/README.md` [V6.2 浮点循环回边与数据依赖](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v62-float/README.md)
- `v62-full-layout/README.md` [V6.2 在完整 VM 中分离 ADD 与分派位置](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v62-full-layout/README.md)
- `v62-layout/README.md` [V6.2 解释器代码布局对照](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v62-layout/README.md)
- `v62-loop/README.md` [V6.2 数值循环回边的取值顺序](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v62-loop/README.md)
- `v62-machine/README.md` [V6.2 整数查表回退与 VM 基线差距](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v62-machine/README.md)
- `v62-path/README.md` [V6.2 表分区和方法调用的验证与设计](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v62-path/README.md)
- `v62-scan/README.md` [V6.2 独立负载验证和设计范围](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v62-scan/README.md)
- `v62-slot/README.md` [V6.2 浮点循环原槽更新与返回值](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v62-slot/README.md)
- `v65/README.md` [V6.5 整数归约移植实验](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v65/README.md)
- `v66/README.md` [V6.6 调用与表写入成本拆分](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v66/README.md)
- `v67-integration/README.md` [V6.7 合入验证与下一轮研究](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v67-integration/README.md)
- `v67-repeat/README.md` [V6.7 三项候选重复验证](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v67-repeat/README.md)
- `v67-repeat/plan.md` [V6.7 复测方案](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v67-repeat/plan.md)
- `v67/README.md` [V6.7 数组写入成本拆分](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v67/README.md)
- `v68/README.md` [V6.8 递归与标准库调用成本](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v68/README.md)
- `v69/README.md` [V6.9 内建调用保护的成本](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v69/README.md)
- `v610/README.md` [V6.10 战斗更新差距分解与整数比较实验](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v610/README.md)
- `v611/README.md` [V6.11 条件跳转和已存在键写入](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v611/README.md)
- `v612/README.md` [V6.12 表写入独立实验与栈访问归因](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v612/README.md)
- `v613/README.md` [V6.13 取指路径与表写入的跨路径影响](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v613/README.md)
- `v614/README.md` [V6.14 取指合流实验](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v614/README.md)
- `v615/README.md` [V6.15 同一目标文件的链接布局对照](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v615/README.md)
- `v616/README.md` [V6.16 业务负载下的布局敏感性](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v616/README.md)
- `v617/README.md` [V6.17 战斗更新的动态指令差](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v617/README.md)
- `v618/README.md` [V6.18 已有键写入的固定成本与碰撞成本](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v618/README.md)
- `v619/README.md` [V6.19 SETI 直接写入实验](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v619/README.md)
- `v620/README.md` [V6.20 表写入命中与回退](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v620/README.md)
- `v621/README.md` [V6.21 表内核与 table 标准库对照审查](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v621/README.md)
- `v622/README.md` [V6.22 单独对齐数组布局](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v622/README.md)
- `v623/README.md` [V6.23 整数哈希覆盖与首次插入](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v623/README.md)
- `v624/README.md` [V6.24 整数新键能否只查一次槽](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v624/README.md)
- `v625/README.md` [V6.25 对象池回退复查](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v625/README.md)
- `v626/README.md` [V6.26 单独处理整数键缺失](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v626/README.md)
- `v626/reproduce.md` [复核说明](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v626/reproduce.md)
- `v627/README.md` [V6.27 表写入函数边界的收益与代价](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v627/README.md)
- `v627/reproduce.md` [复现 V6.27](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v627/reproduce.md)
- `v628/README.md` [V6.28 选择性分离表写入](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v628/README.md)
- `v628/reproduce.md` [复核](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v628/reproduce.md)
- `v629/README.md` [V6.29 表写入调整对矩阵和协程的影响](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v629/README.md)
- `v630/README.md` [V6.30 普通调用能解释多少业务差距](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v630/README.md)
- `v631/README.md` [V6.31 表字段写入的覆盖和交叉影响](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v631/README.md)
- `v632/README.md` [V6.32 局部变量循环的 95 条差额](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v632/README.md)
- `v633/README.md` [V6.33 C 回调的固定成本](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v633/README.md)
- `v634/README.md` [V6.34 C 回调结果验证的实际成本](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v634/README.md)
- `v635/README.md` [V6.35 回调后恢复的成本与覆盖](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v635/README.md)
- `v636/README.md` [V6.36 通用迭代器调用的固定开销](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v636/README.md)
- `v637/README.md` [V6.37 已知函数槽与取指寄存器分配](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v637/README.md)
- `v7-design.md` [V7 决策书 · 找出解释器成本首次分化的位置](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v7-design.md)
- `v7-review/README.md` [V6 得失与替换 main 的决策](https://github.com/owllyi/rs-lua/blob/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32/docs/base/v7-review/README.md)

## V7 至 V9 证据

每份报告可包含多组实验。V8 旧方案另见[替换前快照](https://github.com/owllyi/rs-lua/blob/79da01f142caa7a33be7116b0f9b7f615765c974/docs/v8/PLAN.md)。

### V7

- [PLAN.md](v7/PLAN.md) · V7 · 从完整业务的耗时差距反推执行架构
- [log.tsv](v7/log.tsv) · 逐轮决定、耗时与证据
- [P0/baseline.md](v7/P0/baseline.md) · P0 · 完整解释器基线
- [P1.1/cross.md](v7/P1.1/cross.md) · P1.1 · 完整解释器三方交叉验证
- [P1.2/layers.md](v7/P1.2/layers.md) · P1.2 · 字节码执行成本分层
- [P1.3/factorial.md](v7/P1.3/factorial.md) · P1.3 · 热状态寿命与分派的交互
- [P1.4/objects.md](v7/P1.4/objects.md) · P1.4 · 表节点布局与临时对象生命周期
- [P1.5/gate.md](v7/P1.5/gate.md) · P1.5 完整 VM 组合验证

### V8

- [PLAN.md](v8/PLAN.md) · V8 重设计 · 在完整 Lua 语义下减少连续执行成本
- [8.0.md](v8/8.0.md) · 8.0 · 三条串行路径和硬件需求
- [log.md](v8/log.md) · V8 研究索引
- [8.1.md](v8/8.1.md) · 8.1 · 选中同步内置函数的短字符串结果路径
- [8.2.md](v8/8.2.md) · 8.2 · 让已知类型名避开按字节散列
- [techniques.md](v8/techniques.md) · 8.2a · Rust 生成机器码的公开技术与反例清单
- [8.3.md](v8/8.3.md) · 8.3 · 完整解释器的类型名缓存实验
- [layout.md](v8/layout.md) · V8.3 专项复盘 · 同样的指令为什么慢了约 17%
- [fixed.md](v8/fixed.md) · P0 固定代码布局与 V8.3 复测
- [relative.md](v8/relative.md) · 用相对对齐复核 matrix 回退
- [phase.md](v8/phase.md) · VM 的布局敏感性取决于执行路径
- [cost-plan.md](v8/cost-plan.md) · 历史预登记 · 三方执行成本研究计划（已结束）
- [cost.md](v8/cost.md) · 从同一字节码核算三方执行成本
- [execution-design.md](v8/execution-design.md) · V8 统一执行环境设计
- [review.md](v8/review.md) · V8 独立审查与处理记录
- [r0/README.md](v8/r0/README.md) · R0 · 同帧跳转的重复验证
- [r1/README.md](v8/r1/README.md) · R1 · 零工作交接
- [r2/README.md](v8/r2/README.md) · R2 · 共享执行环境与局部处理的交互

### V9

- [PLAN.md](v9/PLAN.md) · rs-lua V9 ｜固定寄存器窗口与有界 Handler 分派
- [BOUNDARY.md](v9/BOUNDARY.md) · V9.0 栈边界与自然容量
- [RESERVE.md](v9/RESERVE.md) · V9.0b 主动扩栈的成本
- [FOUR.md](v9/FOUR.md) · V9.1a 同底材四组回放
- [TAIL.md](v9/TAIL.md) · V9.1b 指针寻址与有界 Handler 链
- [FLOW.md](v9/FLOW.md) · V9.1c 统一 Handler 是否值得整体重写
- [CALLS.md](v9/CALLS.md) · V9.1d Lua 到 Lua 的调用与恢复
- [FETCH.md](v9/FETCH.md) · V9 P0 取指与分派
- [DECODE.md](v9/DECODE.md) · V9 P0 · 单次解码、直接地址表和寄存器
- [LAYOUT.md](v9/LAYOUT.md) · V9.2.0–2 · 同一矩阵为什么能得出相反判断
- [BLOCKS.md](v9/BLOCKS.md) · V9.3 · 分开移动热点后，哪一组影响最大
- [WORKLOAD.md](v9/WORKLOAD.md) · V9.4 · 用同一份字节码分解业务差额
- [PATHS.md](v9/PATHS.md) · V9.5 · 通用迭代与表访问
- [PAIRED.md](v9/PAIRED.md) · V9.6 · 分离调用后验证和短键写入
- [WRITES.md](v9/WRITES.md) · V9.7 表写入的统一定位与提交

## 逐提交索引

按 Git 拓扑顺序列出。统计包含设计、试验、回退、验证、套件与合入，同一试验可能多次提交，同一提交也可包含多组实验。未留档的临时尝试无法逐项还原。V6 收录本地名称含 v6 的分支从 869f542 起的可达差集，含主线集成。后续为 bfa9abc 至 d013f51 的新增提交。五个仅本地可见的旧提交只列短号，不发布那些分支。

### V6 · 154 个提交

|序|提交|原始记录|
|---:|---|---|
|1|[869f542](https://github.com/owllyi/rs-lua/commit/869f542f20bc7599531da835424a709c897cf6f7)|Design one V6 execution protocol and measure shared dispatch and complete call chains|
|2|[ae0bdea](https://github.com/owllyi/rs-lua/commit/ae0bdea219417e2f7d18238e00f1312a6bd0d4f5)|Address V6 review with resumable field lookups, stack operands and native chain timing|
|3|[6f24318](https://github.com/owllyi/rs-lua/commit/6f243181ac3672cc1a7a4e040df76ca81a127c7e)|Trial V6 single-owner frame handoff, bounded instruction suffix and typed lookup continuations|
|4|[429e1ac](https://github.com/owllyi/rs-lua/commit/429e1ac0e191412c546e4f75dee0bd24c25bebfe)|Separate frame-changing and allocating boundaries from the live execution window|
|5|[7e538f9](https://github.com/owllyi/rs-lua/commit/7e538f91f75a2ee0da0f63625e4a06ac76deb20a)|Bound dispatch with two addresses and keep table identity out of the miss payload|
|6|[cc9c5bd](https://github.com/owllyi/rs-lua/commit/cc9c5bdefd0862b654ce5f9db013cb133f074f74)|Guard resumable field-to-call handoff and preserve paired evidence for three V6 architectures|
|7|[7a65bc3](https://github.com/owllyi/rs-lua/commit/7a65bc33946f5972b595e55463efd3cda3d9ccad)|Document the V6 chain experiment and layout-sensitive results without promoting it|
|8|a314da5 本地|V6 ablation: restore V5 lookup with all other mechanisms unchanged|
|9|ce1c9c0 本地|V6 ablation: restore V5 cursor with all other mechanisms unchanged|
|10|66dd1df 本地|V6 ablation: restore V5 boundary with all other mechanisms unchanged|
|11|[b3cf62c](https://github.com/owllyi/rs-lua/commit/b3cf62ca84c14e81570d9f2819851d86c9db0d0f)|Separate VM implementation and code generation effects with seven matched builds|
|12|53a4476 本地|Trial a single publication proof for static register spans and recheck external words at fetch|
|13|a49b778 本地|Probe safe fixed domains, borrowed spans and joined index proofs outside the VM|
|14|[9207ca1](https://github.com/owllyi/rs-lua/commit/9207ca1b2d39f7ad04819706b9b7558801873098)|Probe safe fixed domains, borrowed spans and joined index proofs outside the VM|
|15|[125348e](https://github.com/owllyi/rs-lua/commit/125348eaa4a89b5a32c109f87c8daff35d816c2d)|Account for VM checks and record a rejected whole-program operand proof with layout controls|
|16|[d4e30ae](https://github.com/owllyi/rs-lua/commit/d4e30ae37a89f2a45f8a6ac2762a6d6debf9d502)|Bind Lua dispatch to published prototypes, aligned saved PCs and consumable register windows|
|17|[6938de7](https://github.com/owllyi/rs-lua/commit/6938de75d16f77b4cd8956ed2e80d2764b7f527e)|Hand installed program identity through Lua frames and separate sticky external validation from hook state|
|18|[64d4641](https://github.com/owllyi/rs-lua/commit/64d4641c5f605f2acf5f477610775da03b6199c6)|Count read-modify-write stack operands in VM instruction traces|
|19|[533b882](https://github.com/owllyi/rs-lua/commit/533b8821917248d6b718186540194baaad8bf9d7)|Transfer installed CIs directly to the single interpreter and carry frame events in one byte|
|20|[e8ec677](https://github.com/owllyi/rs-lua/commit/e8ec677fd2dcc6132c1020164f897a671ec3316f)|Exercise borrowed code across hook yield, stack relocation and mask changes|
|21|[24c4107](https://github.com/owllyi/rs-lua/commit/24c4107b6d67e7da721fa7a657d4ce54a3361c9e)|Retain paired timings, chain counts and reviewed suite outcomes for three frame designs|
|22|[1ca240c](https://github.com/owllyi/rs-lua/commit/1ca240c38e360ce8173a344bd71c988ffa705fb6)|Check that safe code cannot reuse retired windows or forge program, PC and installation tokens|
|23|[5e52583](https://github.com/owllyi/rs-lua/commit/5e52583af35a3e80d3de4e4f640ae054a279df9b)|Include manifest examples and require the private-constructor diagnostics from Rust 1.100.1|
|24|[945329b](https://github.com/owllyi/rs-lua/commit/945329b8ee0f0acc6faee7d41a8cf077f3908e00)|Report frame architecture results against C, V5, main and 0.1.1 with both layout controls|
|25|[1a0ce0a](https://github.com/owllyi/rs-lua/commit/1a0ce0ae542af6a7cafffe1f90f46cd63b87a322)|Transfer the caller directly at one result commit for Lua, host and tail returns|
|26|[e7853ef](https://github.com/owllyi/rs-lua/commit/e7853efef76781ba934e9fff8ca4aca51fa85eef)|Exercise return ownership through protected yield, callback growth and 180-result padding|
|27|[f0938d2](https://github.com/owllyi/rs-lua/commit/f0938d29404a0372357ed16d2987fc50fd470b90)|Publish terminal-code proof and check executable PC at frame and jump boundaries|
|28|[2fd16de](https://github.com/owllyi/rs-lua/commit/2fd16de9bbf94421e3a136ada72de0fab431ca13)|Keep only the instruction pointer live and rebind bounds at nonsequential operations|
|29|[0f85d6c](https://github.com/owllyi/rs-lua/commit/0f85d6cab48f4436e7394bb890745cd8fadd2764)|Check nonterminal code with and without count-hook replay|
|30|[6756a24](https://github.com/owllyi/rs-lua/commit/6756a2478b8fd57b0485a8722a4523fa51c492f6)|Record matched return and cursor controls with three builds and raw chain samples|
|31|[7d89c8f](https://github.com/owllyi/rs-lua/commit/7d89c8fc14d4dcb1b74f84431e5a60ef211344cd)|Document the unified return contract, terminal proof and interface safety results|
|32|[689db1b](https://github.com/owllyi/rs-lua/commit/689db1bf206e8af8eade3ddecb274b5e42907fa5)|Evaluate both V6 timing batches against the frozen V5 thresholds without rounding|
|33|[318aeb7](https://github.com/owllyi/rs-lua/commit/318aeb7cc076cf669cc571ddfb0c2dcb4a4de2c5)|Keep 610 isolated after both layout controls and two held-out workload matrices|
|34|[193a6c9](https://github.com/owllyi/rs-lua/commit/193a6c9f1969dc5c0801f9e01a466ca16ba95c3c)|Isolate loop regressions with four runtime snapshots and identical luac inputs|
|35|[b76165c](https://github.com/owllyi/rs-lua/commit/b76165c01f11ce21b3a441003c31476395bcb47c)|Use published control-flow edges across branches and arithmetic, retaining external target checks|
|36|[ab5343b](https://github.com/owllyi/rs-lua/commit/ab5343bbd0df4931bf7cf2877ce349c4bedc1028)|Reject malformed primary and companion control edges before execution|
|37|[b5ff15f](https://github.com/owllyi/rs-lua/commit/b5ff15f78940eba4a1b221ebcc77b9db14add37f)|Reproduce the bytecode-matched loop timing and relative instruction counts|
|38|[965c71b](https://github.com/owllyi/rs-lua/commit/965c71b9121879487a69e37e9514346c2ff2ec64)|Capture 611 control-flow costs and the first passing native nine-chain screen of this series|
|39|[694643a](https://github.com/owllyi/rs-lua/commit/694643a2558bca24414c63d38f612a2da9a4d49e)|Report the successful 611 CPU screen and unresolved floating loop gap with safety controls|
|40|[1220fc4](https://github.com/owllyi/rs-lua/commit/1220fc4d4a27bfd563e6400f19b966e7fe740776)|Verify 611 against both placement controls, 12 workloads and the ADD and FORLOOP traces|
|41|[e099aa0](https://github.com/owllyi/rs-lua/commit/e099aa015f74589698bd8f4593126d7de37a824a)|Carry the installed closure directly into one activation loop and rebind saved frames on return and resume|
|42|[fd6d16d](https://github.com/owllyi/rs-lua/commit/fd6d16d265e632ba2748d31c4d73f09fc2d068b1)|Resolve activation at the transfer edge and carry only live scalar operands into dispatch|
|43|[1c760b3](https://github.com/owllyi/rs-lua/commit/1c760b3a84fc07cb6e3f33923f76c8f951f8b611)|Transport one Lua status across the interpreter boundary while retaining checked helper results|
|44|[92f5afe](https://github.com/owllyi/rs-lua/commit/92f5afe32629729595fb30fda6ce3ec99df9dde2)|Revert "Transport one Lua status across the interpreter boundary while retaining checked helper results"|
|45|[afa61c6](https://github.com/owllyi/rs-lua/commit/afa61c69385cbdb803ce1e730e6ac54ba9dccd28)|Exercise distinct captures of a shared prototype across fresh, tail, hooked and resumed entries|
|46|[3c26e79](https://github.com/owllyi/rs-lua/commit/3c26e7908dfd5433f0dae13212f6410d9cf0da5f)|Balance the entire CALL and RETURN transition against C and preserve 612–614 instruction traces and paired timings|
|47|[3b7af11](https://github.com/owllyi/rs-lua/commit/3b7af117db53bf3e6b732a39c307ef7c4ef2f2f4)|Keep the 613 layout miss and all safety checks, reserve two independent replication seeds|
|48|[b4a9fff](https://github.com/owllyi/rs-lua/commit/b4a9fff632701dcf2610a8d8059b954decf80904)|Cross-check 613 against 611, V5, main, 0.1.1 and stock Lua on 12 workloads|
|49|[d716f5b](https://github.com/owllyi/rs-lua/commit/d716f5bdbeed7ad6339ff1c21c65189337d0f997)|Document 613 limits and retain the two independent layout retests and matched loop profiles|
|50|[636415f](https://github.com/owllyi/rs-lua/commit/636415f349cfd9796c8aac1d637ef2287c0dbe42)|Evaluate published opcode and CALL continuation proofs across all dispatch and return paths|
|51|[341b1b1](https://github.com/owllyi/rs-lua/commit/341b1b1ab579be07c53c3804d2ca28e9b7bab311)|Test every reserved opcode and CALL fallthrough at and before the end of a program|
|52|[4e1d44d](https://github.com/owllyi/rs-lua/commit/4e1d44deea949af52b4efc36f164be50db117955)|Restore checked caller binding and constrain dispatch to primary words at the fetch boundary|
|53|[75b7749](https://github.com/owllyi/rs-lua/commit/75b77499cb67510538ca0597649a1dbe878826b1)|Test the primary opcode invariant at the single decoder join rather than one predecessor|
|54|[e279f85](https://github.com/owllyi/rs-lua/commit/e279f851a0a078ac8fcc3880f13cdcf16aab0473)|Test all three EXTRAARG consumers under hook replay and prevent transfer to operand data|
|55|[f771c3a](https://github.com/owllyi/rs-lua/commit/f771c3aa3bd340f0de8aab662a70b321b1599694)|Evaluate an exhaustive primary dispatch with the reserved range excluded at the switch|
|56|[8774782](https://github.com/owllyi/rs-lua/commit/8774782c5c5bc3ce64b7d86bac1ed30a82321e56)|Compare a complete SwitchInt over explicit primary opcode sets with the range-pattern dispatch|
|57|[e00c2a2](https://github.com/owllyi/rs-lua/commit/e00c2a21024c7eb44086c4720a18089eb9a5d95e)|Verify equivalent 616–618 dynamic paths and prepare a same-round checked dispatch control|
|58|[1658ee1](https://github.com/owllyi/rs-lua/commit/1658ee1f7325fa0e322401bd84083f6735cdf0ac)|Restore checked dispatch for every word and enumerate all primary opcode alternatives|
|59|[e9224d3](https://github.com/owllyi/rs-lua/commit/e9224d3bfc4809a86dcae38024bb6413b1762811)|Measure checked versus unchecked dispatch in the same rounds and separate loop instruction counts from CPU time|
|60|[323b4cc](https://github.com/owllyi/rs-lua/commit/323b4cc899b4e1d16fcbb940d5acc1b2cfbbc0cb)|Keep the checked 613 dispatch after the instruction savings failed to carry over to floating and array loops|
|61|[0050aef](https://github.com/owllyi/rs-lua/commit/0050aef65ec869b88233652ca2d0958f788d15bc)|Record held-out floating regression and check loop segment counts against workload slopes|
|62|[e86ac5f](https://github.com/owllyi/rs-lua/commit/e86ac5f2b0a94345263d0a46dc14a21702fa1ac7)|Explain the dispatch interaction and verification of the restored byte-identical runtime|
|63|[0abe011](https://github.com/owllyi/rs-lua/commit/0abe0114a5056bab022fe65253f4a8c00759d42e)|Separate loop dependencies from code placement across two logical CPUs and verify dynamic relocations|
|64|[db3e282](https://github.com/owllyi/rs-lua/commit/db3e28262cad079bc030bd994ce15d2f3fea35cf)|Carry fetch policy on the active frame and consume verified primary transfers directly|
|65|[cb2dce2](https://github.com/owllyi/rs-lua/commit/cb2dce291ffc3c9b1400d214d47ca764fc785673)|Isolate validated control transfers with the original frame and hook representation|
|66|[31d04d0](https://github.com/owllyi/rs-lua/commit/31d04d0075c5fc1bf8898946c739418311888e89)|Make LuaFrame the sole owner of the fetch mask including deferred vararg hooks|
|67|[ea6cd0e](https://github.com/owllyi/rs-lua/commit/ea6cd0e067e6cbaa0e7eb387d21e9f2f46e887bc)|Compare transfer proof and frame-owned polling with matched V5 and V6 controls|
|68|[9a45cce](https://github.com/owllyi/rs-lua/commit/9a45cce67ee827c32720f3700d0deaffd27a7c0f)|Exercise borrowed branch targets across hook suspension, relocation, varargs and iteration|
|69|[944c8cd](https://github.com/owllyi/rs-lua/commit/944c8cddae5cb979f9620cf8a00f1d4e8844b628)|Retain the 613 fetch protocol after three full transfer and hook ownership controls|
|70|[cdf644c](https://github.com/owllyi/rs-lua/commit/cdf644cf88b5d48c68362dc12953da47843441a9)|Carry CALL result encoding from the caller to one placement contract for all returns|
|71|[d555445](https://github.com/owllyi/rs-lua/commit/d55544527eb7df807093f05ddf3ce84edb31b900)|Keep the prior placement and call protocol after 624 displaced work to every dispatch|
|72|[c36688b](https://github.com/owllyi/rs-lua/commit/c36688b0811c890642500f0cb920929f3ef78fda)|Document layout sensitivity, verified return placement and the residual call and dispatch gap|
|73|[b1aa3dc](https://github.com/owllyi/rs-lua/commit/b1aa3dca05ac9dc54f3ebc89afe640fb7f5e7a38)|Move protected opcode execution behind one consuming cursor and window boundary|
|74|[04fd7cd](https://github.com/owllyi/rs-lua/commit/04fd7cd62596acc94c3ca8f98251133f49c960df)|Isolate checked fetch and narrow the cursor handoff for measurement before reentry review|
|75|[8b52501](https://github.com/owllyi/rs-lua/commit/8b5250126f6bb93727978fa771d97d664486dd52)|Reacquire the rooted closure and verify its installed program before reading frame sizes|
|76|[a89b7e5](https://github.com/owllyi/rs-lua/commit/a89b7e5f861e1113c54e7e0f89ac90805a92a4eb)|Return only the committed Lua frame across the ordinary precall boundary|
|77|[0cd1518](https://github.com/owllyi/rs-lua/commit/0cd1518fc622f60359f7d801dabc0e5af4f90a22)|Account for complete effect costs and predeclare common comparisons for the boundary experiment|
|78|[91a3d31](https://github.com/owllyi/rs-lua/commit/91a3d31bd1b26a1738ac32224b1b2ed76fcf726c)|Isolate whole-opcode controls after the full cost of reentry and precall outweighed register savings|
|79|[87cca92](https://github.com/owllyi/rs-lua/commit/87cca92bcad64480d1c5a1d20d35e0cc65c2167f)|Complete local assignments and numeric ordering before crossing the protected Lua boundary|
|80|[041c10b](https://github.com/owllyi/rs-lua/commit/041c10bbabe745317ce33f173d8c6349580d256c)|Verify local operations, resumed comparisons and single assignment across the same frame|
|81|[657a0ab](https://github.com/owllyi/rs-lua/commit/657a0ab2e4f7b3e651ebf1022251ff60fbbad143)|Record full-path traces and independent operation costs across five VM boundary designs|
|82|[c0ac255](https://github.com/owllyi/rs-lua/commit/c0ac255c52cb325b48a2b8e7669c53607bb39abf)|Reconcile C and Rust dispatch costs and retain 629 as an isolated timing experiment|
|83|[9d48c42](https://github.com/owllyi/rs-lua/commit/9d48c426a9435a39c0b9f89f07a163e60ece823d)|Start stack transfer tests with the 613r runtime and the expanded 629 regressions|
|84|[c3698ec](https://github.com/owllyi/rs-lua/commit/c3698ec2be9d50d40f1319797a8cec2ed37bc518)|Maintain a conservative stack ownership bound across calls, closes, GC unlink and relocation|
|85|[633b9ff](https://github.com/owllyi/rs-lua/commit/633b9ff9994b45c2c83b1b71d6b5149f29c744d4)|Cross captured slots, stack movement, yielding closes and failed coroutine exits|
|86|[ef2682a](https://github.com/owllyi/rs-lua/commit/ef2682a41f43c803030a54cf004c0b3dc7fc9b99)|Close the stack transfer study with independent timings and stack safety controls|
|87|[70065ec](https://github.com/owllyi/rs-lua/commit/70065ec03124e11ca40a8850b3cda5913b9ff2d9)|Record V6.1 paired coroutine boundary experiments and decision without changing runtime|
|88|[ed5a9c5](https://github.com/owllyi/rs-lua/commit/ed5a9c57af0bba4c5bb4e9b7f4d5253824f11f33)|Define V6.1 coroutine handoff, C observability and rollback contract|
|89|[a04c520](https://github.com/owllyi/rs-lua/commit/a04c5201ca3429e03f0d0577a64e6ae644d85a42)|Hand direct coroutine transfers back to the current guard and preserve error ownership across C boundaries|
|90|[610cd02](https://github.com/owllyi/rs-lua/commit/610cd02eb53ffc9588af784afa7d71e88b1454ec)|Record paired V6.1 runtime measurements and compatibility coverage|
|91|[665f98e](https://github.com/owllyi/rs-lua/commit/665f98e12fb7607d1dd439346c606c5c320d3462)|Separate JSON decoding from coroutine overhead and recheck GC against V6.1|
|92|[3e02580](https://github.com/owllyi/rs-lua/commit/3e02580472f1bd0744c733acb25ef948602bc81a)|Separate text method lookup and table growth costs with paired V6.2 controls|
|93|[30c059b](https://github.com/owllyi/rs-lua/commit/30c059b4757c5cd5ac27cca45a90e844ebedcd55)|Measure table partition stopping bounds and isolate method lookup from C callbacks|
|94|[2bf6da4](https://github.com/owllyi/rs-lua/commit/2bf6da4527d643b407af07f5c781b483ee19ef92)|Compare Lua 5.5.1 lookup and partition paths independently and in combination|
|95|[45764d0](https://github.com/owllyi/rs-lua/commit/45764d06ed06af1f10becf536af197d4b07b7de2)|Isolate integer lookup codegen and trace VM loop instruction deltas|
|96|[312aabe](https://github.com/owllyi/rs-lua/commit/312aabe3d664ef05045833b5f67b155f80bbddee)|Measure GETTABLE closure, cold fallback and dedicated opcode boundaries|
|97|[c0660af](https://github.com/owllyi/rs-lua/commit/c0660af94c61593ab6db084d76364e28de198522)|Isolate VM dispatch span and interrupt polling costs across two CPUs|
|98|[afb4a11](https://github.com/owllyi/rs-lua/commit/afb4a11207a27d1b2b90e5fcaf458f3c5607199d)|Separate numeric loop operand lifetime from floating branch inlining|
|99|[2450c79](https://github.com/owllyi/rs-lua/commit/2450c79d707f1ff025c99fb35fbd15f7a3a3be8d)|Measure layout sensitivity of identical VM code across four link offsets|
|100|[817521d](https://github.com/owllyi/rs-lua/commit/817521d70bcffc2b0cf33e737d134138a3c669a4)|Separate dispatch, arithmetic and loop layout effects with fixed-entry trace replay|
|101|[3419719](https://github.com/owllyi/rs-lua/commit/341971957d22bf14d910c194790f283244c48342)|Isolate ADD and dispatch placement in the full VM with an XOR control|
|102|[1d92b59](https://github.com/owllyi/rs-lua/commit/1d92b59dd6f0f6b80a45fee9047e2360c0211f52)|Document Windows Zen 3 hardware profiling handoff and paired benchmark runner|
|103|[9ca4444](https://github.com/owllyi/rs-lua/commit/9ca4444c28969c76b049d17c155e838de1724513)|Separate floating loop recurrence, argument transfer and helper placement effects|
|104|[6ddfc61](https://github.com/owllyi/rs-lua/commit/6ddfc6113d4013ab933c63e65e6ab03814cc6665)|Evaluate checked in-place float loop updates and compact status returns|
|105|[b42d675](https://github.com/owllyi/rs-lua/commit/b42d675a2cde8417a1d17c489a76230d2fb53603)|Define V7 controlled experiments and compare V6 with main, V5 and Lua 5.5.1|
|106|[73c66a7](https://github.com/owllyi/rs-lua/commit/73c66a782ce21bebfd03657e7905d87d21d44a4a)|Catalog main specializations, rejected trials and workload-first retest criteria|
|107|[03c0e4e](https://github.com/owllyi/rs-lua/commit/03c0e4ebf19ac7635ed4037871ab9f6489dc270a)|Experiment only: batch guarded integer reductions on V6 backedges|
|108|[03ceddc](https://github.com/owllyi/rs-lua/commit/03ceddc878fafc8e3de7574dae4a9caabed07ab8)|Revert "Experiment only: batch guarded integer reductions on V6 backedges"|
|109|[7317ce1](https://github.com/owllyi/rs-lua/commit/7317ce1e8b3ffb57bc7802a74e4c00dbbba6511e)|Record V6 reduction hit coverage and workload results against stock Lua|
|110|[f9b48ca](https://github.com/owllyi/rs-lua/commit/f9b48cab72877186d1e5fda630ad9801bff4df1b)|Add portable Lua 5.5 workload suite with paired reference measurements|
|111|[5042c12](https://github.com/owllyi/rs-lua/commit/5042c12ffecfcb87bb77b2cd7950901a759b19eb)|Record cross-domain baseline and reduction coverage separately from the suite|
|112|[d23643b](https://github.com/owllyi/rs-lua/commit/d23643b02f718cd8cb80798e48db9619a86ef5fd)|Isolate call and table write costs and test protection only on missed stores|
|113|[33087d8](https://github.com/owllyi/rs-lua/commit/33087d8ff2f1598a23cbc02fbb82c9fc5b4775c2)|Decompose array store overhead and cross-check three variants on mixed workloads|
|114|[2243bed](https://github.com/owllyi/rs-lua/commit/2243bed41744e0464c3227b2dee50a36831f7b6d)|Repeat V6.7 candidate comparisons across batches and link layouts with paired controls|
|115|[bc0d7d8](https://github.com/owllyi/rs-lua/commit/bc0d7d8a5f7067bf3cd3a10b892e30bce886c1b5)|Defer VM protection until table write misses and inline the shared probe|
|116|[59a432e](https://github.com/owllyi/rs-lua/commit/59a432e8e42c41c2371c051f533715328146e744)|Record V6 integration timings and prioritize recursive dispatch analysis|
|117|[789d0cd](https://github.com/owllyi/rs-lua/commit/789d0cd484d51830c09434e4991ef91b958f39e3)|Measure recursive VM and builtin call overhead against Lua 5.5.1|
|118|[49900cf](https://github.com/owllyi/rs-lua/commit/49900cf3b7f3a19110ba55191cda2698bf3e240d)|Isolate builtin callback protection costs and measure iterator coverage|
|119|[99b4623](https://github.com/owllyi/rs-lua/commit/99b462333a5c94ede782c5ce0b0a8302c0c93dbd)|Decompose combat VM costs and measure isolated integer ordering changes|
|120|[25a7f61](https://github.com/owllyi/rs-lua/commit/25a7f61fe5818a50d04474f323da14c44767746c)|Trace VM branch and table write costs and benchmark isolated changes|
|121|[f3a1a00](https://github.com/owllyi/rs-lua/commit/f3a1a00af27092cd8688be41d8d677d0243f858f)|Measure table write interactions and trace nonlocal VM memory traffic|
|122|[5654e03](https://github.com/owllyi/rs-lua/commit/5654e0326ae7b6642f703d2f1ef6a09c822f438d)|Trace dispatch PC spills across table write builds and test probe isolation|
|123|[35e614f](https://github.com/owllyi/rs-lua/commit/35e614fbe25a63bedff70ad2fff36e48ee3c55d8)|Test shared VM fetch across write paths and verify matching loop traces|
|124|[fe6b2b3](https://github.com/owllyi/rs-lua/commit/fe6b2b3babba0dd8e0ef621d88dc81df49c8ac08)|Measure VM layout sensitivity with matched relinks and independent timing|
|125|[8d8e410](https://github.com/owllyi/rs-lua/commit/8d8e410915b111c1179ce672f7443acc14d4ec38)|Evaluate layout sensitivity across full workloads and official Lua relinks|
|126|[81e3c43](https://github.com/owllyi/rs-lua/commit/81e3c43a66ee0b0c8258536e956a7878ddc799f3)|Measure marginal VM instruction costs and isolate combat iteration effects|
|127|[2a5ed26](https://github.com/owllyi/rs-lua/commit/2a5ed264013fdf5303d5b1cf77b36a696acf4375)|Separate fixed VM store costs from short-key collision costs|
|128|[4c29921](https://github.com/owllyi/rs-lua/commit/4c29921b61e25ddf0367d6a46f7a0125a4442cb5)|Isolate SETI array stores and measure cross-opcode inlining effects|
|129|[c099825](https://github.com/owllyi/rs-lua/commit/c099825a745c5350c5cccf698348184e51ebb211)|Compare typed Lua table stores across array and hash key domains|
|130|[d23b448](https://github.com/owllyi/rs-lua/commit/d23b448b703b053fdd15e40f8e62700035ad2ff0)|Audit V6 table internals and library against Lua 5.5.1 with differential checks|
|131|[12c95e8](https://github.com/owllyi/rs-lua/commit/12c95e84e96c67857a9a7510687d561e41cc7e8b)|Measure Lua array base reversal in isolation against V6 and C|
|132|[59d37fc](https://github.com/owllyi/rs-lua/commit/59d37fcd51f2ae58bc1abe1829d0f4bca1784bb1)|Isolate integer hash hit savings and measure duplicate slot probes on misses|
|133|[fc3616d](https://github.com/owllyi/rs-lua/commit/fc3616d8ea31581d5894a7f86fb99a29502f143c)|Measure first-probe integer insertion and workload coverage|
|134|[ad81753](https://github.com/owllyi/rs-lua/commit/ad81753d5ec985a231392f416f333d42ff0cbde5)|Retest integer insertion patch across paired VM layouts and pool key distributions|
|135|[b79dc3d](https://github.com/owllyi/rs-lua/commit/b79dc3db6c94ddcb808728652314498bb09d7994)|Isolate integer miss handling and test cross-opcode inlining effects|
|136|[5955d00](https://github.com/owllyi/rs-lua/commit/5955d0001769a494762efe9439933d7ad2138ae3)|Measure table write boundary isolation and hit costs in a factorial experiment|
|137|[1542b44](https://github.com/owllyi/rs-lua/commit/1542b442c1ff40e6e86719ad48fa4b8ebe0a3cea)|Test selective integer and short-string write boundaries with miss reuse|
|138|[5f73a7e](https://github.com/owllyi/rs-lua/commit/5f73a7ef4c6aa729e0c5d6f32036456ebb349f61)|Separate matrix and scheduler costs across matched VM entry offsets|
|139|[01836d2](https://github.com/owllyi/rs-lua/commit/01836d29cbb4f99ac0d3901aa131794b8f2b7fc6)|Measure Lua call coverage and isolate existing table stores against MOVE|
|140|[ee8bbf4](https://github.com/owllyi/rs-lua/commit/ee8bbf45ec2158fc9eb252d63824600d440e9b3b)|Quantify field-store coverage and separate read/write effects across VM layouts|
|141|[3d972dd](https://github.com/owllyi/rs-lua/commit/3d972dd1e1aabd768226c076fc857513463c7875)|Reconcile scalar loop instruction paths and bound dispatch coverage across workloads|
|142|[b2e04eb](https://github.com/owllyi/rs-lua/commit/b2e04eb5fb471b5db396326cdeae80dc861e527f)|Measure C callback overhead with shared identity probes and real iterator loops|
|143|[22b6d9c](https://github.com/owllyi/rs-lua/commit/22b6d9c93edf80cb689704c6b098679afd7a00dc)|Quantify callback return validation reuse and isolate VM call costs|
|144|[e39309c](https://github.com/owllyi/rs-lua/commit/e39309cbf813957e9aadbbce805d98d704352fe3)|Reconcile host call dispatch costs and measure window restoration coverage|
|145|[668335d](https://github.com/owllyi/rs-lua/commit/668335d9df7c86325884f6b392164ac01b1c5899)|Include verified per-stage instruction totals|
|146|[7284191](https://github.com/owllyi/rs-lua/commit/7284191548b932d6315e6d5dcce5bed37eaecd7f)|Separate iterator callback overhead from table lookup and verify workload impact|
|147|[c996569](https://github.com/owllyi/rs-lua/commit/c9965697a84ad1bd5296e28ceebbdfd58e8f3515)|Measure direct iterator slot passing and trace PC spills on unmodified workloads|
|148|[cc5e3ed](https://github.com/owllyi/rs-lua/commit/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32)|Define V7 research questions and bound inconclusive experiments|
|149|[d495c90](https://github.com/owllyi/rs-lua/commit/d495c90af21b2404cee3192a82c9a112ad29fb11)|Add portable Lua 5.5 workload suite with paired reference measurements|
|150|[5a6f6dc](https://github.com/owllyi/rs-lua/commit/5a6f6dccd2625ab2ea240f825403deafbdecdb79)|Extend portable workload coverage and verify report integrity and weighting|
|151|[d3b47e5](https://github.com/owllyi/rs-lua/commit/d3b47e51418d06591abce20ba2438f1ea2fdfb78)|Stage V6.7 VM for integration and preserve dual API built-in routing|
|152|[85b7a80](https://github.com/owllyi/rs-lua/commit/85b7a809a69286846dbbea22e9ba55ad13209ebf)|Derive ABI probes from shared thread storage, metatable array and debug source field|
|153|[d08a848](https://github.com/owllyi/rs-lua/commit/d08a848c87b4fc9eae94145efa064c65a2dc53c3)|Retire unused VM helpers and scope host-only checks to the relevant API builds|
|154|[bfa9abc](https://github.com/owllyi/rs-lua/commit/bfa9abc09f0a00b4483bfa9ffa6ffbaa416eb1f7)|Document V6 integration measurements, known regressions and validation scope in both languages|

### V7 · 7 个提交

|序|提交|原始记录|
|---:|---|---|
|1|[70ac0e1](https://github.com/owllyi/rs-lua/commit/70ac0e1c4421e55f231ac579300ffe9808a9e770)|Plan independent V7 performance research against the integrated V6 baseline|
|2|[6a41043](https://github.com/owllyi/rs-lua/commit/6a410439e7812850379259446fffc11d634af242)|Reproduce V6 baseline across two paired batches and quantify group contributions|
|3|[0f82277](https://github.com/owllyi/rs-lua/commit/0f82277d341847a0241756deab66cb9bdf3704bb)|Cross-check V6 and rust-lua 2.1.0 interpreters against Lua 5.5.1 on both suites|
|4|[c4d1338](https://github.com/owllyi/rs-lua/commit/c4d13385d7ce9fef53c766393ee683532d2d814b)|Measure shared VM dispatch cost and distinguish table and guarded callback overhead|
|5|[c379b3c](https://github.com/owllyi/rs-lua/commit/c379b3cf7e12b1bc0c33fff3f0b495d7f99ea74d)|Reject prototype reload and split arithmetic dispatch after paired V7 layout trials|
|6|[8b27efb](https://github.com/owllyi/rs-lua/commit/8b27efb090a973434d701ad19160351d2012dc65)|Reject node reordering after paired VM and table lifetime experiments|
|7|[792323f](https://github.com/owllyi/rs-lua/commit/792323f632990ae8c85435191ce8d6a87b23a59d)|Record V7 full VM interaction results and pause at P1.5|

### V8 · 17 个提交

|序|提交|原始记录|
|---:|---|---|
|1|[0216f25](https://github.com/owllyi/rs-lua/commit/0216f25181b032cae20139dfee24c546a1c01e80)|Define hardware-first V8 VM research stages, evidence and stop criteria|
|2|[b8fd78c](https://github.com/owllyi/rs-lua/commit/b8fd78ce1042fb3ad1319d8a358f59734aa4dfe8)|Map V6 execution dependencies and falsifiable hardware controls|
|3|[f221591](https://github.com/owllyi/rs-lua/commit/f221591b154869c39d5b8d044e59820f143b10a5)|Validate paired replay and separate builtin string lookup from guard cost|
|4|[544316e](https://github.com/owllyi/rs-lua/commit/544316e85184dab660d0b9c1e125d847903a5fb6)|Add V8 Rust and LLVM research gate and verify safe scalar hash reuse|
|5|[ee85c5f](https://github.com/owllyi/rs-lua/commit/ee85c5f6992bcff8243af62d929cfd2439dcdf51)|Compare type-name cache and prehash on full VMs and document collateral regressions|
|6|[8de3a59](https://github.com/owllyi/rs-lua/commit/8de3a59f86138d98f4f1f45bc9c9422ce8a1f4e1)|Isolate interpreter address sensitivity with fixed-code VM layout controls|
|7|[328a8b9](https://github.com/owllyi/rs-lua/commit/328a8b9187b75074fc266e509d39deed2f043e63)|Control V8.3 text layout and independently pin the VM dispatch table|
|8|[266b85c](https://github.com/owllyi/rs-lua/commit/266b85c1f450e74150cf9ecdf08fdb5d4a5e8ebc)|Report fixed-layout full VM results and independent dispatch-table checks|
|9|[79b3bc8](https://github.com/owllyi/rs-lua/commit/79b3bc83d32f73d0d941bdcc762dc8020ba2d3e4)|Isolate matrix layout sensitivity and test relative VM placement across 36 workloads|
|10|[30afd65](https://github.com/owllyi/rs-lua/commit/30afd65223eb8be36e548c57b39b32f39d76f724)|Measure VM phase sensitivity across opcode orders and LLVM block alignment|
|11|[ad9935b](https://github.com/owllyi/rs-lua/commit/ad9935b2a59807095a4170bdde7bd45608f65291)|Define three-way attribution and prototype gates before experiments|
|12|[79da01f](https://github.com/owllyi/rs-lua/commit/79da01f142caa7a33be7116b0f9b7f615765c974)|Attribute VM, table and builtin costs and reject two full-runtime experiments|
|13|[282a56c](https://github.com/owllyi/rs-lua/commit/282a56c2a5fa06e0d5e34da071a3bb3fb211dfa2)|Replace V8 roadmap with falsifiable execution architecture and independent review|
|14|[6622b9c](https://github.com/owllyi/rs-lua/commit/6622b9ca751f86ade3f11dce83c051578bf410d1)|Preregister R0 shared execution cost test|
|15|[097b249](https://github.com/owllyi/rs-lua/commit/097b249d2168e25fdcdaa17c620d39eb3ecc6778)|Measure R0 execution boundaries and isolate repeated publication checks|
|16|[2cd78bc](https://github.com/owllyi/rs-lua/commit/2cd78bcebda7331769bb8880597a3d440fad4d9e)|Validate zero-work instruction handoff and forced window restoration|
|17|[730daea](https://github.com/owllyi/rs-lua/commit/730daea40711819fff2086d957e1a2e8cfa046ca)|Reject frame-wide dispatch duplication after paired R2 factorial trials|

### V9 · 16 个提交

|序|提交|原始记录|
|---:|---|---|
|1|[a770021](https://github.com/owllyi/rs-lua/commit/a77002157340cec509a5796b71b8bb11b94cbea5)|Document reviewed V9 window, bounded dispatch and C stack contracts|
|2|[a61168b](https://github.com/owllyi/rs-lua/commit/a61168b8ab4413328c553d94b7f318a6f062b235)|V9: verify forced stack moves across recursive C callbacks and measure window capacity|
|3|[c07ab7a](https://github.com/owllyi/rs-lua/commit/c07ab7a74f31c4f90279d257d3efbfafcc6c631d)|Measure selective VM stack reserves, GC retention and coroutine memory for V9|
|4|[643ccd9](https://github.com/owllyi/rs-lua/commit/643ccd9da05c56a505a7a2f27be8e8e3fd5785d1)|Compare V9 register addressing and single-step dispatch on captured VM streams|
|5|[c6f34c5](https://github.com/owllyi/rs-lua/commit/c6f34c5bde98db26ef12b78d81cfe59a5fca5834)|Verify bounded tail dispatch code generation, stack reentry and full VM costs|
|6|[b8bcf56](https://github.com/owllyi/rs-lua/commit/b8bcf56fed07899f1e7019846ad51370555ecb0d)|Model unified dispatch from full VM boundary traces and replay measured chain lengths|
|7|[330a436](https://github.com/owllyi/rs-lua/commit/330a436e085863439b31d659452cc2c19070c3eb)|Attribute Lua call and return costs using shared bytecode, hot blocks and factorial controls|
|8|[a97af96](https://github.com/owllyi/rs-lua/commit/a97af96da66cf1023b70ef00f6eea817d6b1951e)|Measure safe fetch and dispatch alternatives against Lua 5.5.1|
|9|[ac36382](https://github.com/owllyi/rs-lua/commit/ac36382faf4b16f255b742117175ee37f7761283)|Isolate single-mask decoding and direct dispatch costs in the full VM|
|10|[d6b122b](https://github.com/owllyi/rs-lua/commit/d6b122bff811fa66ad5d15e4b1a13da3d506e0bb)|Isolate VM placement effects on dispatch timing with four interpreters and paired retests|
|11|[0f4a3f3](https://github.com/owllyi/rs-lua/commit/0f4a3f32bc551feb1d57d090cd576d6e2bed85a7)|Isolate VM polling boundary sensitivity and test multi-block placement across layouts|
|12|[efb3ae1](https://github.com/owllyi/rs-lua/commit/efb3ae175f64dc1421fb7b9e567b282e4e335971)|Record independent PMU availability checks and limits on layout attribution|
|13|[79340af](https://github.com/owllyi/rs-lua/commit/79340afef6387ecfc73182e0b38a3e8f3a19020a)|Separate iteration and table costs using matched Lua bytecode controls|
|14|[f5c370e](https://github.com/owllyi/rs-lua/commit/f5c370e86ad13a40d405af9abf904ff8e1b16d63)|Trace generic iterator boundaries and isolate existing short-key write costs|
|15|[43854f8](https://github.com/owllyi/rs-lua/commit/43854f8535a04a6734522fcb6920175a92680333)|Separate iterator validation and field update costs in paired VM experiments|
|16|[d013f51](https://github.com/owllyi/rs-lua/commit/d013f51c6ad243e8dae244f2de659de4be45b8f2)|V9.7: compare unified array and hash write boundaries against Lua 5.5.1|
