# Lua 5.5.1 核心函数定位表

按官方 `lvm.c`、`ltm.c`、`lfunc.c`、`ldo.c` 的源文件顺序整理，共 114 处定义，按文件和函数名去重后为 112 项。行号从 Lua 5.5.1 原始源码第 1 行起算。Rust 路径相对仓库根目录，带类型名或模块名的入口可按末段函数名在对应文件中检索。

**范围**　计入静态函数、内联函数和条件编译分支，排除宏、声明、变量和函数体内的指令标签。同一入口承接多个职责时逐行注明。这里只核对源码位置和调用关系，未逐函数证明参数、错误、挂起或资源管理行为等价。

**归类**　“对应”指存在直接处理该职责的入口，“拆分”和“合并”指出职责的分布，“替代”表示采用了不同的控制流或数据结构，“部分”和“未定位”标出未确认覆盖的环节。条件分支单独列出，不累计为多个独立功能。

**运行时选择**　`src/core/lvm.rs` 中的 `runtime::` 指启用 `c-api` 时的通用解释器。离线 `Proto` 也有同名函数，不混作通用解释器。已在 `src/core/ltm.rs` 核实 `luaV_fastget` 和 `luaV_fastset`。两者也被 `runtime::prefix_table` 调用。官方对应的快速访问宏位于 `lvm.h:81` 和 `lvm.h:94`，不计入函数总数。

**核对结果**　对应 24 处、拆分 44 处、合并 26 处、替代 11 处、部分 8 处、未定位 1 处。按定义位置统计，不以比例推算功能完成度。`ldo.c` 中 `relstack` 和 `correctstack` 各有两处互斥定义，`LUAI_TRY` 仅在 C++ 条件分支中是函数。

## lvm.c · 数值转换、比较和虚拟机（32 处）

| 官方定义 | 职责 | Rust 检索入口 | 归类 | 核对说明 |
|---|---|---|---|---|
| `lvm.c:91` `l_strton` | 字符串按 Lua 规则解析成数值 | `src/core/lobject.rs` 的 `TValue::numeric`、`luaO_str2num` | 拆分 | 前者筛选类型，后者解析字节 |
| `lvm.c:108` `luaV_tonumber_` | 整数或可转字符串转为浮点数 | `src/core/lobject.rs` 的 `TValue::numeric`、`TValue::number` | 拆分 | 调用处组合数值化与取浮点值 |
| `lvm.c:126` `luaV_flttointeger` | 按模式取整并检查整数范围 | `src/core/lobject.rs` 的 `exact_integer`<br>`src/core/lvm.rs` 的 `runtime::forprep` | 拆分 | 精确转换与循环边界的向下、向上取整分开 |
| `lvm.c:142` `luaV_tointegerns` | 禁止字符串转换的整数提取 | `src/defs/lobject.rs` 的 `TValue::as_integer`<br>`src/core/lobject.rs` 的 `exact_integer` | 部分 | 按类型提取和精确浮点转换可定位，未见统一模式入口 |
| `lvm.c:157` `luaV_tointeger` | 允许字符串转换的整数提取 | `src/core/lobject.rs` 的 `TValue::to_integer`、`TValue::numeric` | 对应 | 精确模式可定位，循环取整独立处理 |
| `lvm.c:181` `forlimit` | 整数循环终值取整、截断或跳过 | `src/core/lvm.rs` 的 `runtime::forprep` | 合并 | 按步长符号选取舍方向及越界处理 |
| `lvm.c:214` `forprep` | 检查数值循环参数，初始化控制寄存器 | `src/core/lvm.rs` 的 `runtime::forprep`、`runtime::for_error` | 拆分 | 另有离线同名函数，仅看运行时分支 |
| `lvm.c:273` `floatforloop` | 浮点循环累加并判断是否继续 | `src/core/lvm.rs` 的 `runtime::dispatch`、`runtime::run_numeric_block` | 拆分 | 查 `OP_FORLOOP` 的浮点路径，另有数值块优化 |
| `lvm.c:291` `luaV_finishget` | 未命中后沿 `__index` 链查值 | `src/core/ltm.rs` 的 `luaV_finishget`、`luaV_get`、`luaV_fastget` | 对应 | 通用读取先走快速查询，再处理需回退的索引 |
| `lvm.c:334` `luaV_finishset` | 普通写入失败后处理 `__newindex` | `src/core/ltm.rs` 的 `luaV_finishset`、`luaV_set_mode`、`luaV_fastset` | 对应 | 通用写入先尝试原位更新，再处理其他写入 |
| `lvm.c:397` `l_strcmp` | 按区域设置比较可含零字节的字符串 | `src/core/lstring.rs` 的 `TString::collate` | 对应 | 按分段比较结果决定顺序 |
| `lvm.c:432` `LTintfloat` | 整数小于浮点数 | `src/core/lvm.rs` 的 `runtime::int_float`、`runtime::mixed_order` | 合并 | 同一比较器，正向严格小于 |
| `lvm.c:449` `LEintfloat` | 整数小于等于浮点数 | `src/core/lvm.rs` 的 `runtime::int_float`、`runtime::mixed_order` | 合并 | 正向，允许相等 |
| `lvm.c:466` `LTfloatint` | 浮点数小于整数 | `src/core/lvm.rs` 的 `runtime::mixed_order`、`runtime::int_float` | 合并 | 反转比较方向，严格小于 |
| `lvm.c:483` `LEfloatint` | 浮点数小于等于整数 | `src/core/lvm.rs` 的 `runtime::mixed_order`、`runtime::int_float` | 合并 | 反转方向，允许相等 |
| `lvm.c:499` `LTnum` | 数值小于比较 | `src/core/lvm.rs` 的 `runtime::order`、`runtime::mixed_order` | 合并 | 按整数、浮点、混合类型分派 |
| `lvm.c:521` `LEnum` | 数值小于等于比较 | `src/core/lvm.rs` 的 `runtime::order`、`runtime::mixed_order` | 合并 | 与 LTnum 共用路径，以 `le` 区分 |
| `lvm.c:543` `lessthanothers` | 非数值小于，字符串或元方法 | `src/core/lvm.rs` 的 `runtime::mixed_order`<br>`src/core/ltm.rs` 的 `luaV_finishorder` | 拆分 | 字符串排序或 `__lt` 回退 |
| `lvm.c:555` `luaV_lessthan` | 小于运算总入口 | `src/core/ltm.rs` 的 `luaV_order`<br>`src/core/lvm.rs` 的 `runtime::order` | 合并 | `le` 关闭 |
| `lvm.c:565` `lessequalothers` | 非数值小于等于，字符串或元方法 | `src/core/lvm.rs` 的 `runtime::mixed_order`<br>`src/core/ltm.rs` 的 `luaV_finishorder` | 拆分 | 字符串排序或 `__le` 回退 |
| `lvm.c:577` `luaV_lessequal` | 小于等于运算总入口 | `src/core/ltm.rs` 的 `luaV_order`<br>`src/core/lvm.rs` 的 `runtime::order` | 合并 | `le` 开启 |
| `lvm.c:588` `luaV_equalobj` | Lua 对象相等和 `__eq` 判断 | `src/core/ltm.rs` 的 `luaV_equalobj`<br>`src/core/ltable.rs` 的 `TValue::raw_equal` | 拆分 | 原始相等与元方法分层 |
| `lvm.c:674` `copy2buff` | 把相邻字符串复制到连接缓冲 | `src/core/lstring.rs` 的 `luaS_join` | 合并 | 复制过程在新字符串构造中完成 |
| `lvm.c:690` `luaV_concat` | 批量连接，必要时转字符串或调用元方法 | `src/core/lvm.rs` 的 `runtime::luaV_concat`<br>`src/core/lstring.rs` 的 `luaS_join` | 拆分 | 从右向左选择连接区段 |
| `lvm.c:737` `luaV_objlen` | 对象长度，支持 `__len` | `src/core/ltm.rs` 的 `luaV_objlen`<br>`src/core/ltable.rs` 的 `Table::luaH_getn` | 拆分 | 字符串、表和元方法分派 |
| `lvm.c:772` `luaV_idiv` | 有符号整数向下整除 | `src/core/lobject.rs` 的 `luaO_rawarith` | 合并 | 查 `OP_IDIV`，包含零除及余数修正 |
| `lvm.c:792` `luaV_mod` | 整数模运算 | `src/core/lobject.rs` 的 `luaO_rawarith` | 合并 | 查 `OP_MOD`，按除数符号调整余数 |
| `lvm.c:810` `luaV_modf` | 浮点模运算 | `src/core/lobject.rs` 的 `float_remainder`、`luaO_rawarith` | 拆分 | 余数和符号修正在浮点路径 |
| `lvm.c:824` `luaV_shiftl` | 支持负位数和超位宽的移位 | `src/core/lobject.rs` 的 `shift`、`bitwise` | 拆分 | 负数位移反向处理 |
| `lvm.c:840` `pushclosure` | 从子原型和外层上值构造 Lua 闭包 | `src/core/lvm.rs` 的 `runtime::dispatch`<br>`src/core/lfunc.rs` 的 `luaF_newLclosure` | 拆分 | 查 `OP_CLOSURE`，按描述符捕获 |
| `lvm.c:861` `luaV_finishOp` | 协程恢复时完成被中断的指令 | `src/core/lvm.rs` 的 `runtime::luaV_resume`<br>`src/core/lresume.rs` 的 `unroll` | 替代 | 按前一条操作码恢复结果或继续执行 |
| `lvm.c:1204` `luaV_execute` | 运行 Lua 指令循环 | `src/core/lvm.rs` 的 `runtime::luaV_execute`、`runtime::dispatch`、`runtime::start_frame` | 拆分 | Proto 上另有受限同名函数，未混计 |

## ltm.c · 元方法与变参（19 处）

| 官方定义 | 职责 | Rust 检索入口 | 归类 | 核对说明 |
|---|---|---|---|---|
| `ltm.c:38` `luaT_init` | 初始化元事件名称 | `src/core/ltm.rs` 的 `luaT_init` | 对应 | 名称存入共享堆 |
| `ltm.c:60` `luaT_gettm` | 查事件并缓存缺失元方法 | `src/core/ltm.rs` 的 `luaT_gettmbyobj`<br>`src/core/ltable.rs` 的 `Table::luaH_getshort` | 部分 | 可定位短字符串查询，未确认与官方相同的缺失事件位缓存 |
| `ltm.c:71` `luaT_gettmbyobj` | 按值与类型元表查元方法 | `src/core/ltm.rs` 的 `luaT_gettmbyobj`<br>`src/core/ltable.rs` 的 `metatable` | 对应 | 由对象取得元表后查事件 |
| `ltm.c:91` `luaT_objtypename` | 读取 `__name` 或默认类型名 | `src/core/ltm.rs` 的 `object_type`<br>`src/core/lapi.rs` 的 `type_name` | 拆分 | 自定义名称和默认类型分别处理 |
| `ltm.c:103` `luaT_callTM` | 调用不要求返回值的元方法 | `src/core/ltm.rs` 的 `luaT_callTM`<br>`src/core/ldo.rs` 的 `luaD_call` | 合并 | `result` 参数关闭 |
| `ltm.c:119` `luaT_callTMres` | 调用并保留一个返回值 | `src/core/ltm.rs` 的 `luaT_callTM`<br>`src/core/ldo.rs` 的 `luaD_call` | 合并 | `result` 参数开启 |
| `ltm.c:138` `callbinTM` | 依次查询双操作数的元方法并调用 | `src/core/ltm.rs` 的 `method`、`luaT_callTM` | 拆分 | 查找和调用分开 |
| `ltm.c:150` `luaT_trybinTM` | 尝试二元元方法，失败构造类型错误 | `src/core/ltm.rs` 的 `luaT_trybinTM`、`type_error` | 对应 | 按算术、位运算或连接区分错误 |
| `ltm.c:173` `luaT_tryconcatTM` | 连接失败时尝试 `__concat` | `src/core/lvm.rs` 的 `runtime::luaV_concat`<br>`src/core/ltm.rs` 的 `luaT_trybinTM` | 合并 | 使用 `TM_CONCAT` 事件 |
| `ltm.c:180` `luaT_trybinassocTM` | 交换优化后恢复原操作数顺序 | `src/core/lvm.rs` 的 `runtime::dispatch`<br>`src/core/ltm.rs` 的 `luaT_trybinTM` | 合并 | 查 `OP_MMBINK` 和 `OP_MMBINI` 的交换标志 |
| `ltm.c:189` `luaT_trybiniTM` | 整数立即数转值，调用二元元方法 | `src/core/lvm.rs` 的 `runtime::dispatch`<br>`src/core/ltm.rs` 的 `luaT_trybinTM` | 合并 | 查 `OP_MMBINI` |
| `ltm.c:200` `luaT_callorderTM` | 调用比较元方法并判断真值 | `src/core/ltm.rs` 的 `luaV_finishorder`、`luaT_callTM` | 合并 | `__lt` 或 `__le`，未找到时报告类型 |
| `ltm.c:210` `luaT_callorderiTM` | 还原立即数类型与比较方向 | `src/core/lvm.rs` 的 `runtime::dispatch`<br>`src/core/ltm.rs` 的 `luaV_order` | 拆分 | 查 `OP_LTI`、`OP_LEI`、`OP_GTI`、`OP_GEI` |
| `ltm.c:231` `createvarargtab` | 物化带 n 字段的变参表 | `src/core/ltm.rs` 的 `createvarargtab` | 对应 | 表长度独立保存以允许 `nil` 空位 |
| `ltm.c:255` `buildhiddenargs` | 把固定参数移到隐藏变参之后 | `src/core/ltm.rs` 的 `luaT_adjustvarargs` | 合并 | 隐藏参数分支重排栈槽 |
| `ltm.c:272` `luaT_adjustvarargs` | 选择变参表或隐藏变参布局 | `src/core/ltm.rs` 的 `luaT_adjustvarargs`<br>`src/core/lvm.rs` 的 `runtime::prepare` | 对应 | 按帧标志和形参个数分派 |
| `ltm.c:292` `luaT_getvararg` | 按键读取单个隐藏变参 | `src/core/ltm.rs` 的 `luaT_getvararg` | 对应 | 正整数索引与 n 字段 |
| `ltm.c:321` `getnumargs` | 校验变参表中的参数个数 | `src/core/ltm.rs` 的 `luaT_getvarargs` | 合并 | 读取并检查 n 的类型和范围 |
| `ltm.c:338` `luaT_getvarargs` | 复制指定个数或全部变参 | `src/core/ltm.rs` 的 `luaT_getvarargs` | 对应 | 支持隐藏区、表和补 `nil` |

## lfunc.c · 原型、闭包和关闭变量（17 处）

| 官方定义 | 职责 | Rust 检索入口 | 归类 | 核对说明 |
|---|---|---|---|---|
| `lfunc.c:27` `luaF_newCclosure` | 分配带上值槽的 C 闭包 | `src/core/lfunc.rs` 的 `luaF_newCclosure` | 对应 | 创建 C 闭包及上值空间 |
| `lfunc.c:35` `luaF_newLclosure` | 创建 Lua 闭包 | `src/core/lfunc.rs` 的 `luaF_newLclosure` | 对应 | 同时处理原型绑定和捕获 |
| `lfunc.c:48` `luaF_initupvals` | 给主闭包初始化已关闭上值 | `src/core/lfunc.rs` 的 `luaF_newLclosure`、`newupval` | 合并 | 无父闭包时首槽绑定全局环境，其余置 `nil` |
| `lfunc.c:65` `newupval` | 为栈位分配开放上值并插入链表 | `src/core/lfunc.rs` 的 `newupval`、`luaF_findupval` | 拆分 | 分配与链入分离 |
| `lfunc.c:87` `luaF_findupval` | 按栈位置复用或新建上值 | `src/core/lfunc.rs` 的 `luaF_findupval` | 对应 | 按栈位索引匹配 |
| `lfunc.c:107` `callclosemethod` | 调用关闭元方法并控制可挂起性 | `src/core/lfunc.rs` 的 `luaF_close`<br>`src/core/ltm.rs` 的 `luaT_callTM`<br>`src/core/ldo.rs` 的 `luaD_call` | 部分 | 调用可定位，可挂起性由调用环境决定，未核实与官方逐项一致 |
| `lfunc.c:127` `checkclosemth` | 确认待关闭对象支持 `__close` | `src/core/lfunc.rs` 的 `luaF_newtbcupval`、`RuntimeProto::local_name` | 合并 | 失败时使用局部变量名或临时槽说明 |
| `lfunc.c:145` `prepcallclosemth` | 准备正常或异常关闭参数 | `src/core/lfunc.rs` 的 `luaF_close` | 合并 | 正常传对象，异常带最近的错误对象 |
| `lfunc.c:172` `luaF_newtbcupval` | 检查并登记待关闭变量 | `src/core/lfunc.rs` 的 `luaF_newtbcupval`<br>`src/core/lstate.rs` 的 `mark_close` | 拆分 | 跳过假值，以间距串联栈槽 |
| `lfunc.c:186` `luaF_unlinkupval` | 将上值移出开放链 | `src/core/lfunc.rs` 的 `luaF_closeupval`、`UpVal::detach` | 替代 | 关闭时沿链头卸下，未见独立的任意节点摘除函数 |
| `lfunc.c:197` `luaF_closeupval` | 关闭给定栈级以上的开放上值 | `src/core/lfunc.rs` 的 `luaF_closeupval`、`UpVal::detach` | 对应 | 复制值并维护写屏障 |
| `lfunc.c:216` `poptbclist` | 弹出待关闭槽 | `src/core/lstate.rs` 的 `pop_close` | 对应 | 反向跨过用于长间距的零标记 |
| `lfunc.c:230` `luaF_close` | 先关上值，再逐个调用关闭方法 | `src/core/lfunc.rs` 的 `luaF_close` | 对应 | 受保护路径可接续处理剩余项，挂起和协程未保护错误另行传播 |
| `lfunc.c:243` `luaF_newproto` | 分配空的函数原型 | `src/core/lfunc.rs` 的 `empty_proto`、`luaF_newproto` | 拆分 | 空壳分配由 `empty_proto` 承接，后者还做离线原型转换 |
| `lfunc.c:270` `luaF_protosize` | 按所有权统计原型和各数组字节数 | `src/core/lfunc.rs` 的 `RuntimeProto::traverse`<br>`src/core/lmem.rs` 的 `Allocator::bytes` | 未定位 | 前者遍历引用，后者统计分配器总量，均非单原型计量 |
| `lfunc.c:285` `luaF_freeproto` | 释放原型及其拥有的数组 | `src/core/lfunc.rs` 的 `RuntimeProto::free`<br>`src/core/lmem.rs` 的 `ProtoSlice::release_owned` | 拆分 | 借用的固定切片不作自有数组释放 |
| `lfunc.c:303` `luaF_getlocalname` | 按 PC 和序号查有效局部变量名 | `src/core/lfunc.rs` 的 `RuntimeProto::local_name`<br>`src/core/lhooks.rs` 的 `local_name` | 拆分 | 关闭诊断和调试分别使用 |

## ldo.c · 错误保护、栈与调用控制（46 处）

| 官方定义 | 职责 | Rust 检索入口 | 归类 | 核对说明 |
|---|---|---|---|---|
| `ldo.c:81` `LUAI_TRY` | 捕获 Lua 异常并转抛其他层级的异常 | `src/c_api/shim/protect.c` 的 `rs_invoke_c`<br>`src/ffi/bridge.rs` 的 `invoke_c` | 部分 | 仅官方 C++ 且未选长跳转的分支为函数。Rust 在 C 层保护回调，未定位 C++ 异常捕获分支 |
| `ldo.c:112` `luaD_seterrorobj` | 将错误对象放回指定栈位并修正栈顶 | `src/core/ldo.rs` 的 `fail`、`finish_call`<br>`src/core/lvm.rs` 的 `runtime::memory` | 拆分 | 通常错误由调用收尾迁回，内存错误复用预分配对象 |
| `ldo.c:125` `luaD_throw` | 向保护点传播错误，无保护时重置线程或触发 `panic` | `src/c_api/shim/protect.c` 的 `raise_status`<br>`src/ffi/bridge.rs` 的 `rs_prepare_panic`<br>`src/core/ldo.rs` 的 `luaD_unprotected` | 部分 | 直接及一层 lua_resume 转送见 make check-cross-error，更深调用链未验收 |
| `ldo.c:150` `luaD_throwbaselevel` | 跳过内层错误处理器，返回最外保护点 | `src/core/lresume.rs` 的 `rs_closethread`、`rs_pcallk`、`lua_resume` | 替代 | 官方自关闭路径在 Rust 使用 `SELF_CLOSE` 状态逐层返回，在恢复边界重置 |
| `ldo.c:160` `luaD_rawrunprotected` | 建立并恢复临时错误保护点 | `src/c_api/shim/protect.c` 的 `rs_invoke_c`<br>`src/ffi/bridge.rs` 的 `rs_swap_guard`、`invoke_c`<br>`src/core/ldo.rs` 的 `luaD_ccall` | 拆分 | C 回调在跳转保护内执行，Rust 接收状态，原生调用计数另行维护 |
| `ldo.c:215` `luaD_errerr` | 报告错误处理中再次溢出 | `src/core/lstate.rs` 的 `stack_error`<br>`src/core/ldo.rs` 的 `cstack_overflow` | 拆分 | 分别从值栈和 C 调用深度溢出生成二次错误 |
| `ldo.c:228` `luaD_checkminstack` | 确认值栈、调用帧与 C 调用预算能执行简单函数 | `src/core/lgc.rs` 的 `drain_finalizers`<br>`src/core/lstate.rs` 的 `reserve`<br>`src/core/ldo.rs` 的 `luaD_ccall` | 部分 | 终结器路径有预留和调用深度检查，未见同时预留两个调用帧与两层 C 调用的检查 |
| `ldo.c:260` `relstack` | 重分配前将栈指针转换为偏移 | `src/core/lstate.rs` 的 `resize_stack`<br>`src/core/ldo.rs` 的 `CallInfo`<br>`src/core/lfunc.rs` 的 `UpVal` | 替代 | 严格地址分支，默认启用。帧和开放上值常驻栈槽索引 |
| `ldo.c:277` `correctstack` | 按偏移重建栈指针并通知解释器 | `src/core/lstate.rs` 的 `resize_stack`、`slot`<br>`src/core/ldo.rs` 的 `CallInfo` | 替代 | 严格地址分支。更新栈基址，按索引重新访问 |
| `ldo.c:299` `relstack` | 非严格地址分支的空操作 | `src/core/lstate.rs` 的 `resize_stack` | 替代 | 同名条件定义，与第 260 行互斥。Rust 无此配置分支 |
| `ldo.c:305` `correctstack` | 用旧地址和新栈基址校正各引用 | `src/core/lstate.rs` 的 `resize_stack`、`slot`<br>`src/core/lfunc.rs` 的 `UpVal` | 替代 | 同名条件定义，与第 277 行互斥。索引模型无需计算旧地址差值 |
| `ldo.c:330` `luaD_reallocstack` | 调整栈容量，初始化新增槽位 | `src/core/lstate.rs` 的 `resize_stack` | 对应 | 成功后更新栈基址及容量 |
| `ldo.c:361` `luaD_growstack` | 计算扩容目标和溢出后备空间 | `src/core/lstate.rs` 的 `grow_stack`、`check_stack`、`reserve` | 拆分 | 调用方分别接收错误状态或布尔值 |
| `ldo.c:395` `stackinuse` | 按栈顶和活动帧上限计算在用槽数 | `src/core/lstate.rs` 的 `restore_stack_limit`<br>`src/core/ldo.rs` 的 `CallStack::get` | 部分 | 能定位活动帧是否仍占用紧急空间的判断，未见通用最大值计算 |
| `ldo.c:419` `luaD_shrinkstack` | 按在用量收缩值栈并缩减调用帧 | `src/core/lstate.rs` 的 `restore_stack_limit`、`resize_stack` | 部分 | 完整收集时 trim_after_collection 回收值栈容量，阈值与调用帧分配策略不同 |
| `ldo.c:441` `luaD_hook` | 保存现场并分派调试钩子 | `src/core/lhooks.rs` 的 `dispatch`<br>`src/c_api/shim/hooks.inc` 的 `rs_invoke_hook` | 拆分 | Rust 准备事件与恢复状态，C 保护钩子回调 |
| `ldo.c:478` `luaD_hookcall` | 触发调用和尾调用事件 | `src/core/lhooks.rs` 的 `enter_lua`、`call_c` | 拆分 | Lua 帧区分尾调用，C 调用单独分派 |
| `ldo.c:496` `rethook` | 触发返回钩子并更新跟踪位置 | `src/core/lhooks.rs` 的 `on_return`、`dispatch`、`restore` | 拆分 | 结果范围由 `on_return` 传递，调用现场另行恢复 |
| `ldo.c:525` `tryfuncTM` | 把不可直接调用的值转换为 `__call` 调用 | `src/core/ldo.rs` 的 `tryfuncTM` | 对应 | 循环展开元方法链，检查新增参数计数 |
| `ldo.c:542` `genmoveresults` | 按目标个数搬移结果并为不足部分填 `nil` | `src/core/ldo.rs` 的 `moveresults` | 合并 | 通用拷贝循环与单结果分支共用入口 |
| `ldo.c:563` `moveresults` | 按返回需求分支，必要时先关闭变量 | `src/core/ldo.rs` 的 `moveresults`、`finish_c`、`finish_call` | 拆分 | 关闭变量与返回钩子在结果搬移前处理 |
| `ldo.c:607` `luaD_poscall` | 执行返回钩子，调整结果并退回上一帧 | `src/core/ldo.rs` 的 `finish_call`、`finish_c`<br>`src/core/lvm.rs` 的 `runtime::dispatch` | 拆分 | 跨原生边界的收尾和解释器内部返回各有路径 |
| `ldo.c:630` `prepCallInfo` | 分配和初始化下一调用帧 | `src/core/lhooks.rs` 的 `enter`、`enter_lua`<br>`src/core/ldo.rs` 的 `CallStack::push_ref` | 拆分 | 保存父帧，再初始化当前帧和 Lua 寄存器范围 |
| `ldo.c:644` `precallC` | 预留 C 函数栈空间，调用回调并接收结果 | `src/core/ldo.rs` 的 `luaD_call_tm`<br>`src/core/lhooks.rs` 的 `call_c`<br>`src/ffi/bridge.rs` 的 `invoke_c` | 拆分 | 参数与栈检查、调用事件和 C 边界分别处理 |
| `ldo.c:671` `luaD_pretailcall` | 为尾调用复用当前帧或调用 C 函数 | `src/core/lvm.rs` 的 `runtime::dispatch`、`runtime::start_frame`<br>`src/core/ldo.rs` 的 `luaD_call_tm` | 拆分 | 见 `OP_TAILCALL` 分支。Lua 目标复用帧，原生目标走调用辅助入口 |
| `ldo.c:717` `luaD_precall` | 判别被调对象，建立 Lua 帧或执行 C 调用 | `src/core/ldo.rs` 的 `luaD_call_tm`<br>`src/core/lvm.rs` 的 `runtime::dispatch`、`runtime::start_frame` | 拆分 | 原生重入与解释器内部 `OP_CALL` 路径分开 |
| `ldo.c:759` `ccall` | 维护原生调用计数并执行预调用与解释器 | `src/core/ldo.rs` 的 `luaD_ccall`、`luaD_call_tm` | 拆分 | 前者管理深度，后者分派函数并收尾 |
| `ldo.c:777` `luaD_call` | 执行普通调用 | `src/core/ldo.rs` 的 `luaD_call` | 对应 | 根据协程、当前帧和关闭状态选择调用路径 |
| `ldo.c:785` `luaD_callnoyield` | 在禁止挂起期间调用函数 | `src/core/ldo.rs` 的 `luaD_callnoyield` | 对应 | 在调用前后调整协程禁止挂起计数 |
| `ldo.c:806` `finishpcallk` | 恢复可挂起保护调用的错误处理状态 | `src/core/lresume.rs` 的 `rs_pcallk`、`unroll`、`recover` | 拆分 | 即时错误与挂起后错误分别处理，再进入延续回调 |
| `ldo.c:839` `finishCcall` | 恢复被挂起的 C 调用或被中断的关闭操作 | `src/core/lresume.rs` 的 `unroll`、`invoke_k`<br>`src/core/ldo.rs` 的 `finish_call` | 拆分 | 区分延续回调和关闭状态，复用调用收尾 |
| `ldo.c:868` `unroll` | 逐帧恢复 Lua 与 C 调用 | `src/core/lresume.rs` 的 `unroll`<br>`src/core/lvm.rs` 的 `runtime::luaV_resume` | 对应 | 遍历显式激活记录，Lua 帧交还解释器 |
| `ldo.c:886` `findpcall` | 回溯查找可恢复的保护调用帧 | `src/core/lresume.rs` 的 `unroll`、`rs_pcallk` | 替代 | 每个激活记录保存处理器状态，展开时逐帧判断 |
| `ldo.c:901` `resume_error` | 丢弃恢复参数并返回错误 | `src/core/lresume.rs` 的 `lua_resume` | 合并 | 在进入执行前检查线程状态和调用深度 |
| `ldo.c:918` `resume` | 启动协程或从挂起点继续 | `src/core/lresume.rs` 的 `lua_resume`、`unroll`<br>`src/core/ldo.rs` 的 `luaD_ccall` | 拆分 | 首次执行和恢复执行走不同分支 |
| `ldo.c:957` `precover` | 重复恢复可处理的保护调用错误 | `src/core/lresume.rs` 的 `recover`、`unroll`<br>`src/core/ldo.rs` 的 `finish_call` | 替代 | 通过 RECOVER 和逐帧状态传播完成续调 |
| `ldo.c:968` `lua_resume` | 校验恢复条件并报告状态、结果数 | `src/core/lresume.rs` 的 `lua_resume` | 对应 | 管理调用方、运行标记和结果槽 |
| `ldo.c:1003` `lua_isyieldable` | 查询当前线程能否挂起 | `src/core/lresume.rs` 的 `lua_isyieldable` | 对应 | 依据主线程身份及禁止挂起计数判断 |
| `ldo.c:1008` `lua_yieldk` | 保存挂起结果与延续回调 | `src/core/lresume.rs` 的 `rs_yieldk`<br>`src/c_api/shim/resume.inc` 的 `lua_yieldk`<br>`src/core/lhooks.rs` 的 `trace` | 拆分 | 普通挂起通过 C 边界返回，钩子挂起延后到跟踪处理 |
| `ldo.c:1051` `closepaux` | 在受保护回调内关闭给定栈级以上的变量 | `src/core/lfunc.rs` 的 `luaF_close`<br>`src/core/ldo.rs` 的 `finish_call`<br>`src/core/lresume.rs` 的 `close_level` | 合并 | 调用收尾与线程重置分别进入关闭路径 |
| `ldo.c:1061` `luaD_closeprotected` | 在关闭方法报错后继续处理剩余变量 | `src/core/lfunc.rs` 的 `luaF_close`<br>`src/core/lresume.rs` 的 `reset` | 替代 | 受保护关闭循环更新错误对象，线程自关闭另由 `reset` 接续 |
| `ldo.c:1083` `luaD_pcall` | 安装错误处理器并保护调用，失败时恢复状态 | `src/core/ldo.rs` 的 `luaD_pcall`、`finish_call`<br>`src/core/lstate.rs` 的 `restore_stack_limit` | 拆分 | 调用保护计数、帧清理和栈限额恢复分别处理 |
| `ldo.c:1116` `checkmode` | 检查输入模式允许文本或二进制块 | `src/core/lapi.rs` 的 `load_buffer`、`fixed_mode`<br>`src/ffi/bridge.rs` 的 `lua_load` | 拆分 | 普通缓冲与持久二进制输入分开判定 |
| `ldo.c:1129` `f_parser` | 按首字节选择编译或反序列化并生成闭包 | `src/core/lapi.rs` 的 `load_buffer`、`load_fixed`、`finish_proto`<br>`src/core/lparser.rs` 的 `BinaryChunk::compile_at_depth`<br>`src/core/lundump.rs` 的 `load_runtime` | 拆分 | 普通输入与固定缓冲区分流，原型创建后再构造闭包 |
| `ldo.c:1164` `luaD_anchorobj` | 解析期间保护临时对象免受回收 | `src/core/lgc.rs` 的 `building`<br>`src/core/lfunc.rs` 的 `fill_proto` | 替代 | 以构造期根保护运行时原型或闭包，未逐类核对官方锚定表内的所有对象 |
| `ldo.c:1173` `luaD_protectedparser` | 在保护下解析输入并清理临时数据 | `src/ffi/bridge.rs` 的 `lua_load`<br>`src/c_api/shim/protect.c` 的 `rs_read_piece`<br>`src/core/lapi.rs` 的 `load_buffer`、`load_failure` | 拆分 | C 保护读取回调，Rust 管理缓冲和错误状态，未验证全部禁止挂起边界 |
