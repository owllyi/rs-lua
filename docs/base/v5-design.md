# rs-lua V5 · 整体重写 Lua 5.5.1 执行内核

**V5 设计 1.1 · 已通过[独立设计复核](v5-review.md)，可进入一次性集成开发。** 本文规定设计、实施范围及验收条件，尚未启动 V5 编码。目标是一次替换整个执行状态模型，保留可回退的 Git 记录，最终只交付一套解释器。异常体系暂缓重写，保留其跨语言边界。

## 1. 为什么重写，证据能证明什么

V4 让 PC、寄存器、调用帧与旧的位置管理机制共存。局部取指变短并未抵消换帧和重建状态的成本。V5 的验证假设是让 Lua 帧持有恢复所需的唯一状态，消除每轮或每次切帧的重复位置转换。仍须通过完整实现证明收益。

|同一实验内的每层动态指令数|官方 C|原基线 ce551d6|试验一|试验二|
|---|---:|---:|---:|---:|
|受控整数 for，固定栈原型|183|461|364f02f 整槽 138|a077e4f 分字段 134|
|同一整数 for，完整运行时|183|461|23d4e1c 首版 540|a705816 修正版 529|
|历史 while，完整运行时|183|478|局部指针版 64fafaa 为 521|a705816 为 546|

整数原型使用 C 宿主的真实闭包、上值和官方字节码。固定 1024 个槽、128 个帧，关闭 GC，只执行有限整数指令、固定参数及单结果，不处理一般重入、搬栈或任意字节码。分字段版四项耗时为 C 的 0.62–0.91 倍。完整修正版四项为 1.90–2.08 倍。已有产品的 StackValue::set 本来就分开写值和标签。不能把原型当作完整基线，也不能据此认定某种 CPU 停顿是唯一原因。

|历史 while，含下一分派|C|原基线|修正版|V5 预算|
|---|---:|---:|---:|---:|
|CALL|97|210|241|105|
|RETURN1|43|129|160|48|
|GETUPVAL|22|82|90|25|
|MOVE|21|57|55|22|
|合计|183|478|546|200|

另一种划分下，C 主循环与 precall 为 128、55，原基线为 418、60，修正版为 482、57，另有 pop_frame 7。增加的 68 条中有 62 条位于 CALL 与 RETURN1 路径。两张分类不能相加。单改 precall 即使追平也只省 2 条。见 [完整实验记录](v4-context.md)、局部指针实验（a7ac4e6） 和 [V4 安全契约](v4-design.md)。局部实验文档保存在分支 experiment/v4-pc-register 的 a7ac4e6。

## 2. 边界与唯一实现

C Lua 5.5.1 是执行语义和控制流参照。按 [源码校验清单](lua551-source.sha256) 固定 61 个文件，Rust 1.100.1。1∶1 要求操作码、状态迁移、可观察副作用、错误和恢复顺序可对照。Rust 所有权、宿主续体、异步通知和外部输入保护允许有差异，每项列出理由、实测成本及测试。内部布局目标与公开 C ABI 分开验收。

```text
C API + shim ─┐
              ├─ lua_State / global_State ─ 单一 luaV_execute
Rust API ─────┘       │     │       │             │
                     栈    帧链    闭包及上值     Hook / 恢复
                       └─────┴───────┴──── GC 根与屏障
```

- 建议从干净的 ce551d626597aff4f062ccfaf56e78ac4fbd1d14 创建 `rewrite/v5-clean-core`。开工前固定当时公开 main 的真实 SHA，先清点其后续功能、修复、测试和构建差异。若基线缺功能，先把等价需求和回归样例纳入交付清单，不能通过换基线删掉功能。保留 main、原型、V4 两次失败及此文档分支。设计文档与评审单独带入，禁止合并 V4 实验代码。
- 保留词法、解析、编译、指令编号、字节码格式、CLI、luac、标准库逻辑、C 头文件、C 保护层、Rust 公共接口和原测试。只保留与旧执行状态无关的实现。公开符号、feature、链接、模块加载和错误行为保持稳定。
- 删除旧分派、前缀执行器（如存在）、特殊循环识别、组合指令捷径、双 PC、旧执行上下文、旧帧适配和旧 VM 回退。不能通过改名复用。禁止引入按脚本、输入、测试名、原型形状或热点模式选择的执行路径。只保留官方操作码本身的条件分支。
- 整体替换 `core/lvm.rs`、`core/lvm/runtime/`、`core/ldo.rs`、`core/lstate.rs`、`core/lresume.rs`、`core/lhooks.rs`、`core/active.rs`、`core/upvalue.rs` 的执行状态和控制流。同步重写值、闭包、元方法、分配、GC、调试、表、字符串及 userdata 中依赖旧表示的部分。`core/lvm/offline.rs` 只能使用新 VM。

## 3. 文件与责任分配

路径相对 src。以现有模块路径为落点。按 C 文件职责分解，不为对齐文件名破坏公开路径。下列为计划接口，非实现声明。

|Rust 文件|官方参照及主要职责|
|---|---|
|defs/lobject.rs、core/lobject.rs|lobject.h 的 Value、TValue、StackValue、StkIdRel、CommonHeader、setobj 与类型提取，数值转换保持 lobject.c 规则|
|core/lstate.rs|lstate.h/c 的 lua_State、global_State、CallInfo、base_ci、luaE_extendCI、luaE_shrinkCI、freeCI、线程初始化及释放|
|core/lmem.rs、core/ldo.rs|lmem.c、ldo.c 的分配、relstack、correctstack、luaD_reallocstack、growstack、shrinkstack、precall、pretailcall、poscall|
|core/lfunc.rs、core/upvalue.rs|lfunc.c 的 Proto、LClosure、UpVal、luaF_findupval、unlinkupval、closeupval、luaF_close，lapi.c 的上值身份、访问与 join|
|core/lgc.rs、core/lcheckmemory.rs|lgc.c 的标记、remarkupvals、traversethread、atomic、分代、屏障及结构检查|
|core/lvm.rs、core/lvm/runtime/execute.rs|lvm.c 的 luaV_execute、vmfetch、RA/RB/RC、Protect、luaV_finishOp，唯一分派入口。算术、比较、转换、恢复可分文件，不能另起分派器|
|core/ltm.rs、core/ltable.rs、core/lstring.rs、core/luserdata.rs|ltm.c、ltable.c、lstring.c、lapi.c 的变参、元方法、表读写、字符串、userdata 和屏障|
|core/lresume.rs、core/active.rs|ldo.c 的 resume、unroll、finishCcall、finishpcallk，对应受保护调用、宿主续体、借用及重入|
|core/ldebug.rs、core/lhooks.rs、cli/lua.rs|ldebug.c 的 luaG_tracecall、luaG_traceexec、lua_sethook、栈帧和局部变量访问，lua.c 的中断语义|
|defs/lopcodes.rs、core/lundump.rs、core/ldump.rs、core/lfunc/text.rs|lopcodes.h、lundump.c、ldump.c、lcode.c 的逐码约束、原型发布与读写|
|core/lapi.rs、c_api/、ffi/、rust_api/、libs/、cli/|外部 API、保护跳板、Rust 借用、标准库与工具。禁止直接访问已淘汰布局|

## 4. 内存布局和分配约束

先用官方头文件生成 sizeof、alignof、offsetof、标志位、函数签名及分配序列表，再以 Rust 的 repr(C)、offset_of! 与静态断言对照。以下数字适用于默认 Linux x86-64 LP64 目标，Windows x64 LLP64 和其他配置必须各自探测。不能因内部布局近似就承诺跨语言互换私有对象。

|类型|目标布局及不变量|对照|
|---|---|---|
|Value / TValue|8 字节联合体与 1 字节 tag，TValue 16。指针保留来源。函数指针遵守实际 ABI，允许空时使用可空表示。禁止按错误 tag 解释联合体|lobject.h 的 TValuefields|
|StackValue|16 字节，值从偏移 0 开始，tag 在 8，关闭链 delta 在 10。先读取有效载荷和标签再逐字段写，允许自复制，禁止覆盖 delta 或读取未初始化 payload 和 padding|lobject.h 148–155|
|CallInfo|64 字节，func/top/previous/next 在 0/8/16/24，u 在 32，u2 在 56，callstatus 在 60。Lua 与 C 变体互斥|lstate.h 187–211，tests/c/first_frame.c、wide_frame.c|
|UpVal|40 字节，CommonHeader 原字段前缀，位置联合体 v 在 16，开放双向链接或关闭 TValue 共用偏移 24。previous 指向前驱链接槽|lobject.h 680–694，tests/c/closure_storage.c|
|线程与闭包|按平台测量附加空间、线程、base_ci 和闭包尾数组。保留 thread_storage.c 的 C 与 full 分配约束，Rust 续体不得无条件扩大每个 Lua 帧|lstate.h 285 起，lobject.h 697 起|

CommonHeader 是内嵌字段前缀，不能把带尾部填充的独立结构无条件嵌入所有对象。初始化所有可读槽的有效载荷与标签。Lua 帧 u.l 存 savedpc、trap、nextraargs，宿主 u.c 存 k、old_errfunc、ctx。u2 依保护调用、挂起或关闭阶段使用 funcidx、nyield 或 nres。按 CIST 标志和当前操作解释字段，先写后发布。禁止沿用拆分 nres 到栈索引高位的补丁。

线程、嵌入哨兵、上值及动态帧在最终地址原位构造。先分配检查对齐及大小，用 MaybeUninit 逐字段初始化，建立最小可遍历状态和独立根，再做下一次可能触发 GC 的分配。初始化失败倒序摘链、释放已取得资源。发布后禁止拷贝自引用对象。动态 CI 从 next 复用或按 lstate.c 71–120 单独分配，双向连接。只裁剪非活动且没有恢复引用的帧。每次复用重新初始化活动字段。跨回调的调试句柄用受保护身份或有效作用域，帧地址重用不得复活旧句柄。

**布局实测与约束。** 本轮 Linux x86-64 默认配置的 C 探针见附录。C 的 lua_State 208 字节不含额外空间。tests/c/thread_storage.c:8–45 分别要求 C 模式 216、full 240 字节线程块，另有 720 字节初始栈，压入每个实际调用帧增加 64 字节。Rust 续体槽、深度及标志只能用 full / Rust 专有扩展预算。禁止按帧附加第二列 Activation、隐藏一次单独分配或修改测试。实现前按字段列出两个平台的尺寸、偏移和分配事件，包括主线程和子线程。布局探针失败则停止放行，不能靠删减语义换大小。

建议将 C 兼容线程前缀放在紧邻额外空间的原位对象，full 的附加 24 字节按 16 字节 Option<Continuation>（当前为 Box<dyn NextStep>）和 8 字节深度、标志及保留位预算，关联身份由挂起的当前帧及状态判别。不得将扩展插入 lua_getextraspace 与线程之间。Rust-only 与 full 共享语义，C-only 不包含原生续体。目标平台逐项验证大小，额外的同步状态只在执行该宿主调用的作用域保存，跨挂起状态必须落到有效帧或自有续体，不能指回已返回的宿主栈。

## 5. 一个执行状态与一次栈搬迁

线程拥有 stack、stack_last、top、ci、base_ci、openupval、tbclist、twups 和 Hook 状态。活动寄存器窗口以 ci.func 后一槽为 base。ci.top 描述帧保证容量，操作数合法范围由原型和变参状态决定。栈顶记录实际活跃值。宿主临时授权不得扩大字节码合法窗口。PC 指向活动闭包持有的不可变 Proto.code，尾后一位只可保存。

普通执行只保留物理栈指针。跨可能重入、GC、扩缩栈、调用、元方法、Hook、挂起或线程切换前，发布必要 PC、top、错误位置和根，临时栈位置转为经检查的偏移。返回后先重新取得线程、帧、窗口和仍要访问的槽，按 C 顺序重读可能被改写的值。重新持根只能保证存活。

|搬迁步骤|ldo.c 260–290、330–353 的严格地址路径|
|---|---|
|预检|核对同一活分配、字节偏移、对齐、容量乘法、最大栈、错误预留、额外槽、全部活动帧上界、最高捕获和关闭链。失败时不改任何地址|
|relstack|保存旧分配、容量、gcstopem，统一把 top、tbclist、开放 v、活动 CI 至哨兵的 func/top 写成字节偏移。已关闭上值及闲置帧不参与|
|分配|禁止应急 GC，调用符合约定的分配器一次，立即恢复 gcstopem。过渡期禁止重入、回调执行 Lua、panic、提前返回和长跳转。不得调用会自动 GC 重试的通用路径|
|成功|始终由新分配指针重新派生所有地址，即使地址数值未变。重建 stack_last，初始化新槽，置活动 Lua 帧 trap，恢复后才能观察、分配或回调|
|失败|使用仍有效的原分配恢复所有位置和 trap，恢复后按 raiseerror 返回失败或抛错。栈事务禁止自行重试。按 lmem.c:176–188 仅成功改变 GC 债务，失败时原账本不动。CI 普通分配可按官方条件应急回收后重试，分别用 wide_frame.c 与 first_frame.c 验证|

## 6. UpValue 与 GC 同时切换

开放时 v.p 直接指向线程栈中的值，关闭后指向对象内部 u.value。GETUPVAL 不经过 owner → 描述符 → level。不能在旧 40 字节单元上再加指针。GC 中的旧灰链和 owner 依赖必须一起替换。

1. 按栈位置降序查找，重复捕获共享同一单元。分配可能搬栈，返回后重新定位槽与插入点。双向链接修复 previous。首次捕获加入不强持根的 twups，链外哨兵指回自身。
2. 活线程扫描活栈和开放上值。开放单元保持灰色，不能再占用通用 gray 链字段。闭合单元访问其内部值。年龄关系、旧到新边按 lgc.c 329–355、406–425、695–720、1543 起处理。原子阶段从 twups 摘出白线程或空链，对存活上值所指的值重标并传播。复活后仍有开放链的线程重新登记。
3. 关闭时先保留有效槽值、摘链并修复前驱，随后覆盖 union，v 指向内部值。非白单元按 luaF_closeupval 转黑并补屏障。SETUPVAL、捕获、debug.upvaluejoin、表与 userdata 写入各自核对屏障。
4. 释放线程前先处理存活开放单元，禁止释放栈后再读旧地址。核对 lfunc.c 87、197，lstate.c 305，lgc.c 的原子、弱表、终结、扫除顺序及全停机顺序。测试跨协程共享、仅余闭包、强制回收、复活、代际和 OOM。

### 6.1 Rust 独有根和双向释放顺序

按 ce551d6 的 core/lgc.rs::mark_roots、core/active.rs::scope/trace 和 rust_api/roots.rs 逐项登记迁移。根扫描覆盖主线程、当前线程及调用祖先、注册表、类型元表、构造中对象、等待终结对象及其子图、强句柄、宿主回调持有的独立根和等待恢复的续体所拥有的强句柄。弱句柄不延长寿命。新增根在下一次可分配操作前发布，标记中通过屏障或原子重扫保证可达。所有者 VM 与令牌代际匹配才允许取值，错误、撤销或释放恰好注销一次。不得跨回调持有根表的借用。

同步重入链由作用域记录 VM 身份、正在执行的线程身份和独立根。进入宿主前入链，正常、错误、挂起或 panic 被截获后均在作用域失效前出链。挂起先把需保留的根移交到存活对象，再出链。不能用 lua_resume 的 from 代替此链。tests/c/ancestor_access.c:7–22 在 from 为 NULL 时仍会修改祖先、扩栈、GC 并报错。后代不得因不同 VM 共用线程局部链而跨 VM 标记。测试还须覆盖仅存强句柄、降为弱句柄、回调改写参数、构造中 OOM、待终结对象跨紧急 GC。

|根类别|持有人与建立时间|追踪及撤销|
|---|---|---|
|强 / 弱 Rust 句柄|每 VM 的 Roots，pin 时先登记再暴露。弱句柄只有弱令牌|根重扫并检查 VM 与代际，最后强令牌释放后撤槽，弱升级失败不得读取旧槽|
|构造根、待终结对象|构造者在下一次可分配调用前登记。待终结链在分离后持有|构造中只扫已发布字段，移交新根后摘除，失败反序回滚。紧急 GC 跨轮保留待终结链，实际执行时另持根至返回|
|活动线程、祖先、回调临时值|active 作用域在回调前注册线程与独立根，按 VM 隔离|所有可见的同步祖先均可被扫描。错误、panic 捕获、正常返回和挂起均撤销，挂起先交接|
|异步续体、暂停帧|线程拥有挂起状态，续体捕获使用强句柄或拥有值，不保存指向借用栈的引用|暂停线程可达时扫描值栈和活动帧，强句柄遵循 Roots 契约。恢复取走，取消与销毁清理，避免续体强持自身导致永久环|
|官方根与栈|全局注册表、类型元表、主线程和存活线程|标记启动和原子阶段遵循 C 规则，关闭顺序先停止外部访问，再释放根与存储|

Rust 对象访问按字段拆借。GC 头、栈分配、宿主根表和执行字段的读写范围分别记录。在可重入调用前结束整线程、帧、栈切片及根表的 Rust 借用，只传同步作用域认可的裸身份，返回后重新 resolve 并按字段短借用。GC 修改头部不得与整对象共享引用重叠。核对 src/core/lstate.rs 的现有分离语义，不能因匹配 C 布局丢掉它。验收还包括 tests/native_lifetime.rs、vm_nested_debug.lua、vm_reentry.lua、thread_storage.c。

无写屏障的栈按 lgc.c:695–720 重访，包括 lua_xmove 改写的已扫描协程。原子阶段重扫可达活动栈和开放链并清空死亡区，紧急 GC 不缩栈。已标记的开放上值仍须标记其当前所指值。禁止用 twups 代替上述根。GC 两种扫除次序必须都安全：

- 单元先死，lgc.c:829–843 的 freeupval 先从开放链摘除，更新前驱链接和后继 previous，再释放单元。所有者死亡时不能再次访问这个单元。
- 线程先死，按 lstate.c:305–312 在栈有效时关闭余下全部开放单元，之后才销毁帧和栈。存活闭包必须能从关闭单元读回值。释放线程不调用用户 __close。显式 reset/close 按 lstate.c:315 起进入保护关闭，另测关闭失败、终结器复活和全局停机。

**链表互斥。** twups 链与线程 grayagain 使用不同字段，前者不使线程存活。老线程或传播期线程进入 grayagain，开放单元年龄不得老于所属线程，单元的开放链和关闭值不能同时有效。关闭和修复链的半程禁止分配、回调或观察。全局停机先处理须执行的关闭和终结，禁止新外部入口，再按仍活跃的链关系逐个摘除，最后释放主栈和全局状态。以 tests/c/gcopen.c、upvalue_relocation.c 及 vm_open_upvalues.lua 为起点，增加同一死线程同时拥有活、死捕获的双顺序检查，记录链完整性、关闭次数、年龄、上值身份和最终账本。

## 7. 从加载到分派

### 7.1 可执行条件

由加载器和编译器共同建立可执行条件。验证标记绑定不可变原型、实际长度、配置与生命周期，不能由外部传入。默认外部块只按字节读取，检查尺寸、对齐、递归深度、长度算术、常量类型、闭包捕获描述符、指令和调试表。直接引用固定缓冲必须保证只读、稳定和保活，安全入口无法保证时复制。原型树全部完成才发布。保持 Lua 5.5.1 字节码不变，不向文件写入 Rust 私有元数据。

从 lopcodes.h 235–347 的 85 个操作码生成对照账本，核对 [已有覆盖清单](opcodes.md)。每行写明编号、C 分支、Rust 处理函数、读写跨度、k/常量与上值、PC、配对、top、关闭责任、可重入点、错误/恢复、证明位置和测试。区分 LOADKX/EXTRAARG、MMBIN、JMP、TFOR 配对的直接消费和挂起后继续。验证所有跳转、合流点、隐含寄存器、开放结果、VARARGPREP 位移与捕获覆盖。只有完整证明的事实才移除检查。未证明事实在同一执行器内保留检查，不能默默拒绝合法官方块。任何非法访问在形成越界指针前中止。

**证明的有效期。** 文本编译、常规及固定二进制、公开 Proto、离线执行和 C/Rust 宿主加载必须汇入相同发布契约。不能将 core/lundump.rs 的 checked_prefix 视作完整证明。常量、指令和捕获描述只在所属原型保持只读期间可复用。每次指针派生还须证明当前活动分配、无溢出、初始化、合法槽范围和实际动态类型。

- CALL、TAILCALL、开放返回、变参搬移及结果区覆盖前，检查函数槽、仍活跃的开放捕获、TBC 链和将被覆盖区间的互斥或合法关闭顺序。区分临时值可被覆盖与不可覆盖的调用者根。若入口无法证明，必须在产生覆盖前动态验证。所有 RETURN、RETURN0、RETURN1 必须在退帧或覆盖前验证尚存捕获与关闭责任，缺少关闭位不可留下失效栈引用。拒绝违规输入前不得破坏帧、根和关闭链。任何可改写的槽都不能作为跨回调的唯一持根。
- Hook、debug.setlocal、upvaluejoin、回调、重入、GC 和 resume 后，先按当前帧重新取得地址，重读被允许修改的标签、值、循环控制量、开放 top、捕获身份和结果跨度。不能把旧类型证明用于新值。配对取指区分通常顺序消费、跳转目标与允许的独立恢复位置。未证明前不准无检查读取。测试变更控制槽、回调扩栈、畸形配对、截断、跨度溢出和动态顶合流，错误应可控且无越界。

`Proto::execute_with`、`trace_with` 以及 lua_load、load、loadfile、reader 与固定输入路径均受约束。`rust_api/bytecode.rs:34–44` 中 unsafe 的 `Bytecode::from_trusted_bytes` 要求可信编译器的未改写输出，结构解析不证明控制流。不得把该契约暗中赋予安全入口。即使可信输入也要重验 Hook 改写的 FORLOOP 控制槽、SETLIST 表目标、调用目标与上值。禁止持有跨 GC 的整个 RuntimeProto 引用，只可在保活与不可变条件下借用独立指令区。

### 7.2 唯一主循环

对照 lvm.c 1108–1235、1726–1837 和 1942 起。以下为控制流伪码，验证与失效规则对每条路径生效。

```text
startfunc  → 从 hookmask 初始化 trap
returning  → 取得 ci、闭包、常量、savedpc，按 C 处理 tracecall，重取 base
fetch      → 消费待决 CLI 通知，trap 非零才 traceexec 并刷新 base
             读取合法 pc 并推进一次，解码，按实际操作数形成 RA/RB/RC
dispatch   → 叶操作留在 fetch
             可能搬栈的操作先保存状态，操作内重取失效地址
             新 Lua 帧走 startfunc，返回上层走 returning，fresh 退出本次入口
```

局部只长期保留 ci、cl、base、pc、常量和 trap。普通指令不维护镜像索引、通用恢复对象或复制整帧。savepc 只发布下一 PC。savestate 还设置 top。Protect、ProtectNT、checkGC 保留不同的 top 规则。取值与写回之间可能触发元方法时必须重取目标。单条指令内部也要执行失效检查，不能拖到下一轮取指。

### 7.3 调用、返回和续执行

|边界|动作与唯一责任方|
|---|---|
|CALL|B 非零设置参数顶，B 为零消费开放 top。保存下一 PC。luaD_precall 区分 Lua、宿主与 __call。检查可覆盖范围、容量，预留并初始化 CI，发布后补缺参。Lua 到 Lua 不复制全部参数、不递归调用 Rust 执行器|
|TAILCALL / VARARGPREP|依 ldo.c 671 起与 ltm.c 处理关闭、重叠搬移、隐藏实参、nextraargs、变参表及延迟 Hook。容量差按有符号范围处理，复用调用者结果约定，C 目标单独走 poscall|
|RETURN|恢复真实结果数，可能关闭时先保存 nres、保证可见根、调用 luaF_close。重取结果槽，修正变参函数位置，luaD_poscall 统一完成 Hook、结果搬移和退帧|
|RETURN0/1|有 Hook 走官方通用分支。无 Hook 时按调用者需求切回前帧并在旧帧仍有效时移动结果，区分零、单、多、MULTRET、补 nil 和重叠。保留原 CI 的 CIST_FRESH 判定，禁止重复递交|
|宿主与受保护调用|C 帧拥有 k、ctx、old_errfunc 和保护状态。Rust 续体只保存自身所有权与保护水位，按受保护帧身份关联，完成、报错、重置和关闭均恰好释放一次。禁止第二套 Lua 帧和重复写入结果数|
|Yield / resume|ldo.c 839–984 的 resume、unroll、finishCcall、finishpcallk 与 lvm.c 861 起的 luaV_finishOp 各处理自己的未完成操作。区分 Hook、元方法、比较跳转、拼接、泛型迭代、关闭重试。记录下一 PC、已提交副作用、nres 和关闭进度，恢复后不重复回调|

每次转换对照 PC、当前帧、func、base、top、CI.top、结果数、关闭链、错误值和事件次数。外部 API 的 debug 读写、重入和协程转移不得改写仍被假定为不可变的函数根。

### 7.4 旧宿主状态的替换表

|ce551d6 的状态|V5 唯一所有者与消费点|
|---|---|
|FrameSlot、Activation.base/func/wanted/watermark、Next::Lua|活动 CI 的 func、callstatus 结果契约、previous 与入口 FRESH。新建解释器入口才设 FRESH，普通 Lua 调用和尾调不得新建宿主激活。保护水位属于对应受保护宿主帧，回退只裁剪其后的帧|
|Next::Callback、handler、errfunc|宿主 CI 的 k、ctx、old_errfunc、CIST_YPCALL、允许 Hook 位、恢复状态与 u2.funcidx。失败恢复先找有效保护边界，按 finishpcallk 恢复错误处理器和可关闭状态，再由 finishCcall 调用 k。不可让已退栈的 Rust 局部变量持有恢复职责|
|Next::Closing、transfer|返回中关闭使用 CIST_CLSRET 与 u2.nres，挂起交付用对应挂起帧的 u2.nyield，错误状态按受保护帧和恢复状态流转。不同活跃阶段禁止同时借用同一 union 字段。清理可再次挂起，先完成当前关闭项再继续，不能重复释放|
|Next::Native、native_next|每线程仅允许一个待恢复的自有 Rust 续体，绑定被挂起的宿主帧。禁止嵌套同步边界、已有待恢复项或待关闭槽时非法挂起。按 lresume.rs:282–366 只交付新 nargs，先取走旧续体再调用，二次挂起建立新所有权。拒绝、错误、reset、close 和销毁均走一次释放边界|
|active、外部错误转移|同步根链与受保护错误路由相互独立。保留无法正常返回的跨线程错误转移、主线程 panic 处理和不可 yield 深度，不让私有状态码泄漏为公共 Lua 状态|

**恢复入口按 lvm.c:861–917、ldo.c:918–945 拆分。** Hook 中挂起时指令尚未执行，恢复丢弃新参数、回退一次 savedpc 并用 HOOKYIELD 防止重复通知。普通宿主挂起走 k 或直接 poscall 后 unroll。MMBIN 系列取 savedpc 前两条定位目标，单目、取表等消费一次元方法结果。比较按结果与 k 决定是否跳过 JMP。CONCAT 合入结果后继续，允许再次挂起。CLOSE 回退一条，RETURN 按 ra+nres 重建 top 再回退一条。CALL、TAILCALL、TFORCALL 与写表族不重复已完成的写入。用可观察副作用计数和 C 轨迹核对每一种恢复。

**错误与挂起状态表。** 对照 lapi.c:1104、ldo.c:563–616、791–859、918–945、988–1035，保护链和当前帧可以分别拥有不同的 u2。

|状态|u2 与状态位|恢复及释放时机|
|---|---|---|
|受保护调用|保护帧 funcidx、YPCALL、OAH、RECST，u.c.old_errfunc 存旧错误处理器|出错恢复 allowhook 后在原位置保护关闭。再次挂起保持 RECST，新错误替换原错误。成功放置错误对象、修复栈、清 RECST/YPCALL 并恢复 errfunc，才可进入 k|
|宿主返回中关闭|关闭帧 nres 与 CLSRET|finishCcall 重做 poscall 的未完成部分，不重调 k，不重复调用已关闭项。最终才退帧|
|普通 yield / Hook yield|产生 yield 的帧 nyield，Hook 用 HOOKYIELD，必要时复原计数|交付时读取 nyield，不覆盖祖先的 funcidx 或 nres。Hook 恢复按上一段规则消费一次标志，回调错误走保护恢复|
|未保护错误|线程状态及原失败栈|保留错误对象和可调试帧至显式关闭或销毁，不能在传播时抢先清栈。SELF_CLOSE、RECOVER、FORWARD 是内部控制流，分别交给关闭、保护恢复、主线程错误路由消费，不当作 Lua 返回值|

验收 hook_error.c、cross_thread_error.c、hook_grants.c、y_hooks.c、continuation_chain.c、resume_oom.c 及多次关闭挂起用例。逐次记录错误槽、Hook 许可位、关闭及续体调用和释放次数。

## 8. Hook、异步通知和 unsafe 责任

- ldebug.c 133、910、936 对照同步设置、tracecall、traceexec。修改 Hook 时更新所有受影响帧 trap，同一行回跳、计数归零、Hook 自修改、允许回调位、变参延迟事件和 Hook yield 防重均须对照。栈搬迁后置 trap，跳转、循环回边、Protect 和返回按 C 刷新。
- CLI 继续每次普通取指前原子轮询，计入成本。信号处理器只发通知，不遍历 VM 或调用分配器。异步 lua_sethook 的平台条件独立核验，不能把 volatile 当成原子同步，未证明时列为兼容性缺口。
- unsafe 限于内部取指、寄存器、字段复制、帧及栈、GC 对象、上值与 FFI。安全外壳负责输入、长度、类型、持根和所有权。每个块注明分配来源、有效范围、初始化、别名、存活、失效和重取。禁止通过别名访问仍独占借用的状态。不得持有跨 GC 的整对象引用、跨回调的栈引用或跨释放的帧指针。对外 Rust API 保持安全。
- 维持原异常体系。C 跳转只落在最近 C 保护层，不穿越 Rust 帧。Rust 传播明确的成功、错误、挂起状态，释放借用并恢复有效根后才退出。panic 不越过 FFI，分配失败或重入不得暴露半发布帧。纯 Rust 构建不引入 C 工具链，动态模块沿用 C ABI，不引入 Rust Plugin ABI。

## 9. 一次实施与回退

下表为同一候选树内的工作分工，按依赖编译和提交。允许中途做正确性测试，只有统一集成后决定接受与否。不得合入半迁移状态。

|编号|任务|完成证据|
|---|---|---|
|A|冻结源码、main、基线、C 参照、构建开关、原始数据和例外清单|SHA、二进制、字节码、编译器、规则及目录清单|
|B|删除旧执行入口、旧分派、旧帧和快速路径|从入口到处理器的调用图及残留检查|
|C|原位初始化值、线程、帧和联合体|布局探针、构造失败账本、句柄失效测试|
|D|一起替换栈、Closure、UpVal 与 GC 开放链|移动、缩栈、失败回滚、孤儿捕获和屏障轨迹|
|E|唯一解释循环、加载验证、全部官方操作码|85 行逐码表、官方字节码双向测试|
|F|CALL、TAILCALL、RETURN 及所有变参语义|C 对照帧、退帧、结果和失败轨迹|
|G|GC、Hook、协程、保护边界|跨边界、重入、故障注入和续体生命周期测试|
|H|接入 C API、Rust API、标准库、CLI、luac|三模式构建、宿主与模块测试|
|I|整树回归、内存安全、长测与普通 Release 性能|原始记录、差异分类、失败复现命令|
|J|独立检查旧实现残留、安全假设和验收结果|审查报告、纯对齐基线 SHA、接受或整树退回|

开发分支定期本地提交，main 不动。禁止以旧 VM 回退路径解决无法编译的问题。出现可证明的地址失效、分配契约破坏、未知结果差异或重大回退，保留失败提交和证据，修正统一设计后再测。回退以冻结的整树为单位。后续专属优化另开分支。公开推送、合并及发布不在本次授权范围。

**切换边界。** B–H 是同一工作树的协作依赖，不能按字母顺序先交付删除入口的破损分支。A 先保留可构建锚点，布局探针和新测试可独立存档。开发草稿只在隔离工作分支存档。第一个对外可运行候选提交一次包含 B–H、所有调用点及唯一分派，不保留临时桥。I/J 用这个提交或其完整修复提交复测。回退演练用 git worktree add --detach 在独立目录检出冻结 SHA，比较树和原始字节码摘要，在原工具链重跑下列构建、正确性和指令命令。回退时不覆盖用户工作树。旧 Dispatch 枚举可保留公开签名，必须证明每一项均走同一入口，不能只按名称判断。

**两个独立决定。** 按 plan.md 第 15、130 行，结构、语义、安全与可复现性合格即可原样冻结纯对齐 Base，必须归档其性能和差距，不因未达速度目标而篡改样本。结构或安全不合格的实验只留失败记录。冻结 Base 不等于 V5 达标，更不表示允许合并。完整候选必须另过第 10 节的指令、逐项耗时和回退检查。

## 10. 统一验收

### 正确性及安全

- 另做无默认特性 cargo check。Rust 默认、`--no-default-features --features c-api`、`--no-default-features --features full` 独立构建与测试。纯 Rust 用宿主执行相同样本。比对 C 头文件、导出符号、调用约定、变参、错误保护、分配器、C 扩展动态加载、Rust 回调和双接口互调。Linux 与 Windows 同 SHA 记录构建差异。
- 全部保留测试，运行官方 5.5.1 测试与 C 同配置对照。报告原版、平台适配、跳过和已知差异四类，未跑不得写通过。覆盖官方二进制与文本、调试和剥离、共享上值、错误对象、Hook 序列、协程、终结、关闭可多次挂起。保留 V4 的 check-base-frames、控制轨迹、16 项中断、算术和控制矩阵、千结果关闭压力测试。
- 严格对照首次/持续 OOM、原址和强制搬栈、裁帧、增量和分代、弱表与复活、线程释放、关闭中报错及回调重入。记录分配大小、次数、峰值和释放账本。ASan、Memcheck、可隔离的 Miri、独立 unsafe 审核及同一二进制连续 86400 CPU 秒长测（保留心跳、哈希和结束记录）分别记录。不同 SHA 或二进制的时长不累加。未覆盖平台或工具列为缺口。

### 性能及判定

1. 以官方 C、冻结 main、V5 为正式比较对象，ce551d6 用于历史解释，134 条原型只做受限参照。普通 release full、同平台、同输入、相同 GC/Hook 语义，PGO 单独报告，禁止为达标关闭功能。
2. 主要指令门槛使用 tools/base_ir.py 的 depth4/depth8 历史 while。各深度取 11000 与 1000 次的动态 Ir 增量，再用深度 8 减 4，除以 40000。至少两批，核对返回值与动态路径。Lackey 地址匹配失败须报告，不能编造拆分。每层 ≤220 只是早期诊断，最终沿用 plan.md 每批未取整 ≤200，禁止放宽。整数 for 单独测，不混算，也不把每层当每条字节码。历史深度差分脚本固定暂停 GC 只用于归因，不能用该例外跑正式耗时矩阵。
3. 按 [原计划](plan.md) 的 12 项逐项验收。tools/runtime_matrix.py 的 p01、p04、p05、p06、p07、gc_inc、gc_gen、coroutine，加 tests/thirdparty/bench.py 的 dkjson、json.lua、lunajson、lua-cjson 四条 pipeline。固定 CPU、工具链、二进制与输入，随机交错至少两批，每批 12 轮。逐项校验输出，取同轮候选/C 的 CPU 耗时比中位数，按较差一批判断。每项 ≤1.10 初期通过，每项 ≤1.05 计划完成。几何均值只能补充展示。逐项与 main、0.1.1 分别配对，任一批至少 10/12 轮慢超 5% 即回退，禁止当作通过。与 ce551d6 的差异另列。冲突、贴近阈值、同版噪声超 5% 时复测并保留全部记录。CPU 时间、墙钟和离散度分列。
4. 有硬件计数器时记录 cycles、instructions、IPC、分支错误、L1I/L1D、机器栈访问。区分真实硬件、静态反汇编和模拟计数。缺数据不得归因于某一硬件瓶颈。

### 最终审查清单

- [ ] 仓库搜索、调用图、链接产物和执行轨迹共同确认旧解释器、旧上下文、特化循环、双分派及 fallback 已删除。
- [ ] PC、寄存器、CI、栈、UpValue、CALL、RETURN、Hook 均逐项与官方实现对应，差异逐条解释。
- [ ] GC、协程、异常边界、三种接口使用同一内核，无旧状态桥接层。
- [ ] 完成平台、配置、功能、安全与故障验收，公开列出未覆盖边界。
- [ ] 指令与耗时分别达标，保留数据、版本和可回退提交。

未满足以上条件的树不得称为 V5 完成。文档审查通过仅表示设计可进入实施，不能替代运行验证。

## 附录 A · 冻结点与迁移白名单

本次仅读本地引用。main 和 origin/main 均为 `f10ea56d33983bd8c990bdb5ba8a95ac9a026ad7`，未刷新远端。v0.1.1 为 `a71add3154aa446ef684c08b18becf85fb5aa045`。ce551d6 包含本地 main，另有 107 个提交。设计分支继承了 V4 实验历史，不能直接作为 V5 实现分支。新树创建时复核主线、分歧和依赖变化。

从文档分支按路径取用本设计和独立审核记录。另从 dc4d498 仅取下列文件，按 SHA-256 核对。保留原目录或同步更新引用。不得带入 V4 的 Rust VM、实验动态库、构建产物或未审查的脚本。opcodes.md 的旧行号绑定 ce551d6，V5 切换后按新 SHA 重生成。工具若硬编码旧函数名或地址，应先对历史二进制复现旧结果，再支持新符号并独立核算地址。

|文件|SHA-256|
|---|---|
|docs/base/v4-context.md|`de64c93e9f3e75bac8b4d7b6d0ef26ad56c2a352973941af951dcb9b162ac713`|
|experiments/v4-loop/close-stress.lua|`b013180b1ac45670be75100ad4d6e9ec5ce3658e893921b3b7bc9a48a5a5cade`|

## 附录 B · 验收入口与记录

以下为未来候选的命令清单，本轮没有运行 V5。使用独立构建目录或逐项归档，不能把 make 默认 build 的 c-api 覆盖物当作 full。LUA_SRC 指向核验过的官方 src，LUA_TESTS 指向同版官方测试目录。命令在仓库根目录分别执行并检查退出状态，归档构建日志、版本、features、profile、环境和 SHA-256。

```sh
cargo build --locked --no-default-features --lib --bin luac
cargo build --locked --release --no-default-features --features c-api
cargo test --locked --no-default-features --features c-api --lib
cargo test --locked --features rust-macros --test native_macros
cargo test --locked --features full,rust-macros --test native_macros
make check-native-only
make check-native-official check-api-matrix LUA_SRC="$LUA_SRC" LUA_TESTS="$LUA_TESTS"
make abi check-p0 LUA_SRC="$LUA_SRC" LUA_TESTS="$LUA_TESTS"
make official official-cross official-api LUA_SRC="$LUA_SRC" LUA_TESTS="$LUA_TESTS"
make official-all-private LUA_SRC="$LUA_SRC" LUA_TESTS="$LUA_TESTS"
make check-base-frames check-base-coverage LUA_SRC="$LUA_SRC"
make full
python3 -B tests/interrupt.py target/release/lua
target/release/lua -E experiments/v4-loop/close-stress.lua
python3 -B tools/base_ir.py "$LUA_SRC/luac" "$LUA_SRC/lua" target/release/lua
```

- 覆盖普通 release 的 panic=abort 和 native-release 的 panic=unwind。前者对潜在 panic 用隔离进程验收，不能许诺捕获。后者在 Rust 边界捕获、清理和报告，不允许展开越过 C。测试 C11、C++17 宿主，纯 Rust 禁用项目 C 编译器与归档器，核对无 C 导出和无 C 模块搜索器。宏配置及无特性模式独立保留。单列官方 all.lua 验收。make official-all-private 通过 tools/official_all.py 在两端临时 CLI 启用私有 T 并运行未改写的 all.lua。记录目标、脚本摘要和两端完成标志。make official、official-cross、official-api 不包含该项，私有探针也不能替代普通构建。
- tools/base_ir.py 默认仅测总量，地址拆分另传 `--lackey` 指定适用平台的 Valgrind，并记录加载偏移。普通 full 的计时 CSV 分别运行 `python3 tools/perf_gate.py runtime.csv pipeline.csv --require-c-target`。在本次基线该工具只有 1.10 严格开关，1.05 目标须从未舍入的 summarize 结果逐项独立检查，不得误用相对旧版的 1.05 回退线。
- Linux `make check-soak-day` 默认构建 c-api。full 单独 make full 后按 Makefile:717–723 复制快照，写 sha256，使用该快照运行 `-E tests/soak.lua 86400`，把标准输出和错误存入该目录 day.log，再用 `python3 -B tools/verify_soak.py "$dir" "$candidate"` 核对快照、候选、摘要、心跳、CPU 秒及最终 PASS。两种模式各自固定，不得合计。Windows 不使用 Linux /proc，须独立记录同 SHA 的平台计时与内存采样等价方案，缺失则未验收。

## 附录 C · 已执行的官方布局探针

本次实测为 Debian GCC 14.2.0、Linux x86-64、官方默认头文件。以下程序使用 `cc -std=c11 -Wall -Wextra -Werror -I"$LUA_SRC" layout.c -o layout`。输出中斜杠分隔大小与对齐，其余为字节偏移。只验证 C 布局，不能据此宣称 V5 Rust 布局已通过。

```c
#include <stdio.h>
#include <stddef.h>
#include "lstate.h"
#define TYPE(T) printf("%s %zu/%zu\n",#T,sizeof(T),_Alignof(T))
#define FIELD(T,F) printf("%s.%s %zu\n",#T,#F,offsetof(T,F))
int main(void) {
 TYPE(Value); TYPE(TValue); TYPE(StackValue); TYPE(UpVal); TYPE(CallInfo);
 TYPE(lua_State); TYPE(StkIdRel); TYPE(Instruction); TYPE(LClosure);
 FIELD(TValue,tt_); FIELD(StackValue,tbclist.delta);
 FIELD(CallInfo,func); FIELD(CallInfo,top); FIELD(CallInfo,previous);
 FIELD(CallInfo,next); FIELD(CallInfo,u); FIELD(CallInfo,u.l.trap);
 FIELD(CallInfo,u.l.nextraargs); FIELD(CallInfo,u.c.ctx);
 FIELD(CallInfo,u2); FIELD(CallInfo,callstatus);
 FIELD(UpVal,v); FIELD(UpVal,u); FIELD(UpVal,u.open.previous);
 FIELD(lua_State,ci); FIELD(lua_State,twups); FIELD(lua_State,base_ci);
 FIELD(lua_State,hookmask); FIELD(LClosure,upvals);
 return 0;
}
```

```text
Value 8/8
TValue 16/8
StackValue 16/8
UpVal 40/8
CallInfo 64/8
lua_State 208/8
StkIdRel 8/8
Instruction 4/4
LClosure 40/8
TValue.tt_ 8
StackValue.tbclist.delta 10
CallInfo.func 0
CallInfo.top 8
CallInfo.previous 16
CallInfo.next 24
CallInfo.u 32
CallInfo.u.l.trap 40
CallInfo.u.l.nextraargs 44
CallInfo.u.c.ctx 48
CallInfo.u2 56
CallInfo.callstatus 60
UpVal.v 16
UpVal.u 24
UpVal.u.open.previous 32
lua_State.ci 32
lua_State.twups 80
lua_State.base_ci 96
lua_State.hookmask 196
LClosure.upvals 32
```
