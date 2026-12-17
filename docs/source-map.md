# Lua 5.5.1 源文件与 rs-lua 对照

本表按官方 `src/` 的 34 个 `.c` 和 27 个 `.h` 逐个核对，共 61 项。路径相对仓库根目录。每行列出主要承接文件和可检索的函数或类型，便于从官方模块找到 Rust 实现。

**构建模式**　下表中的 shim 和公开 C 入口适用于 `c-api`。仅 `rust-api` 时由 `src/libs/lregister.rs` 选择 Rust 开库函数，`src/libs/loadlib.rs` 只注册预加载和 Lua 文件搜索器。双接口同时开启时仍共享同一套 VM 和标准库。

**核对范围**　只做静态源码核对。已检查清单无漏项或重复，列出的路径存在，85 个操作码的编号和助记名一致。公开头文件中的 `lua.h`、`lauxlib.h`、`luaconf.h`、`lualib.h` 与官方逐字节一致。另有同样一致的 C++ 包装头 `src/c_api/include/lua.hpp`，未计入 61 项。

**如何读表**　“主模块”和“拆分”描述实现归属，“替代”说明用了不同模型，“部分”标出缺少直接对应或配置范围受限的部分。入口可定位、编译后导出符号、ABI 一致和行为等价需要分别验证。表中没有以文件数或入口数推算完成率。

**构建边界**　`src/lib.rs` 汇总 Rust 接口。`src/core/mod.rs`、`src/libs/mod.rs`、`src/ffi/mod.rs`、`src/defs/mod.rs` 组织模块。通用 VM 的 `runtime`、调试钩子、协程和多数库受 `c-api` 特性控制。离线 `Proto::execute_integer` 与 `luaU_undump` 各有限制，不能用这两个入口界定整个 VM 的能力。

## 入口与外部接口

| 官方文件 | 主要作用 | Rust 主要文件 | 关键入口或替代模型 | 对应范围 |
|---|---|---|---|---|
| `lua.c` | 解释器选项、脚本、环境变量和交互循环 | `src/cli/lua.rs`、`src/cli/readline.rs`、`src/libs/traceback.rs`、`src/c_api/shim/cli.inc` | `options`、`pmain`、`repl` 和消息处理器 | 拆分。`SIGINT` 通过原子标志与 VM 安全点投递，覆盖受保护循环 |
| `luac.c` | 编译、合并、反汇编和剥离调试信息 | `src/cli/luac.rs`、`src/core/luac.rs`、`src/core/lfile.rs` | `compile_luac`、`combine`、`list`、`encode_luac` 操作离线原型 | 拆分 |
| `lapi.c` | 栈、类型转换、表、调用、加载及导出 | `src/c_api/table.rs`、`src/c_api/userdata.rs`、`src/c_api/gc.rs`、`src/c_api/stack.rs`、`src/c_api/state.rs`、`src/c_api/value.rs`、`src/core/lapi.rs`、`src/ffi/bridge.rs`、`src/core/lresume.rs`、`src/core/luserdata.rs`、`src/c_api/shim/protect.c` | 如 `lua_gettop`、`rs_getfield`、`lua_load`、`rs_dump_data`。异常边界由 C 包装 | 拆分。其他接口散见状态、协程与调试模块 |
| `lauxlib.c` | 辅助 API、检查、缓冲、注册、文件加载和回溯 | `src/libs/lauxlib.rs`、`src/libs/lcheck.rs`、`src/libs/lbuffer.rs`、`src/libs/lregister.rs`、`src/libs/lauxmeta.rs`、`src/libs/loadfile.rs`、`src/libs/traceback.rs`、`src/libs/loslib.rs`、`src/core/lfile.rs`、`src/core/luserdata.rs` | `luaL_newstate`、`luaL_loadfilex`、`rs_l_traceback`、`file_result` 等。变参、缓冲和跳转另有 C 包装 | 拆分。详见下方辅助层说明 |
| `linit.c` | 按位选择立即加载或预加载的标准库 | `src/libs/lregister.rs`、`src/c_api/shim/register.inc` | `STANDARD_LIBS`、`Register::selected`、`rs_luaL_openselectedlibs` | 合并。十个库槽均有入口 |

## 编译、字节码与输入

| 官方文件 | 主要作用 | Rust 主要文件 | 关键入口或替代模型 | 对应范围 |
|---|---|---|---|---|
| `lctype.c` | 词法字符分类表 | `src/core/llex.rs` | `alpha`、`whitespace` 等字节谓词与 `CHAR_CLASS` 分类表的 `NAME_CONTINUE` 标志 | 替代。按用途分类 |
| `llex.c` | 词法分析、关键字、字符串、数值和预读 | `src/core/llex.rs`、`src/core/lparser.rs`、`src/core/lobject.rs` | `LexState::luaX_next`、`reserved`、`Parser::lookahead`、`luaO_str2num` | 拆分 |
| `lparser.c` | 语法、词法作用域、函数体、声明和跳转 | `src/core/lparser.rs`、`src/core/lcode.rs` | `BinaryChunk::compile`、`Parser::statlist`、`expr`、`globalstat`、`leave_scope` | 拆分。解析时直接生成指令 |
| `lcode.c` | 指令发射、常量池、折叠、跳转回填和行表 | `src/core/lcode.rs`、`src/core/lparser.rs` | `FuncState::emit`、`addk`、`fix_line`、`finish`，以及 `fold`、`branch`、`patch` | 拆分。部分生成逻辑与解析器合并 |
| `lopcodes.c` | 指令模式元数据、栈顶输入判定 | `src/defs/lopcodes.rs`、`src/core/lcode.rs`、`src/core/lvm.rs`、`src/core/luac.rs`、`src/core/lhooks.rs` | `uses_top` 对应 `luaP_isIT` 的输入判断。`dispatch` 的 `OP_SETLIST` 分支按 `vb` 决定是否使用栈顶 | 部分。未见集中式 `luaP_opmodes` 表 |
| `ldump.c` | 序列化函数原型、常量和调试信息 | `src/core/ldump.rs`、`src/core/lapi.rs`、`src/c_api/shim/protect.c` | `DumpState::dumpFunction`、`BinaryChunk::encode`、`rs_dump_data` | 拆分。先生成整块，再由 C 调用写入器，成功后发送结束标记 |
| `lundump.c` | 校验块头、解码、重建运行时原型 | `src/core/lundump.rs`、`src/core/lfunc.rs`、`src/core/lzio.rs` | `BinaryChunk::decode`、`load_runtime`、`FixedChunk`。离线检查与运行时装载分流 | 拆分。`luaU_undump` 还有额外的离线限制 |
| `lzio.c` | 读取分片输入和缓冲数据 | `src/core/lzio.rs`、`src/ffi/bridge.rs`、`src/c_api/shim/protect.c` | `Zio`、`ReaderBuffer`、`lua_load`、`rs_read_piece` | 替代。普通多片输入有聚合路径，固定块可借用数据 |

## 执行、对象与内存

| 官方文件 | 主要作用 | Rust 主要文件 | 关键入口或替代模型 | 对应范围 |
|---|---|---|---|---|
| `lstate.c` | 创建、管理和关闭主状态及线程 | `src/c_api/state.rs`、`src/c_api/thread.rs`、`src/core/lstate.rs`、`src/core/lresume.rs`、`src/core/ldo.rs`、`src/core/lgc.rs` | `lua_newstate`、`lua_close`、`rs_newthread`、`rs_closethread` | 拆分 |
| `ldo.c` | 调用栈、受保护调用、异常恢复、挂起与恢复 | `src/core/ldo.rs`、`src/core/lresume.rs`、`src/core/lstate.rs`、`src/ffi/bridge.rs`、`src/c_api/shim/protect.c`、`src/c_api/shim/resume.inc` | `luaD_call`、`luaD_pcall`、`lua_resume`、`recover`、`unroll`。Rust 传递状态，C 处理非局部跳转 | 拆分。保护式加载还经 `lua_load` |
| `lvm.c` | 指令执行、数值运算、比较、索引和连接 | `src/core/lvm.rs`、`src/core/ltm.rs`、`src/core/lobject.rs` | `runtime::luaV_execute`、`dispatch`、`luaV_resume`、`luaV_concat`、`luaV_finishget`、`luaO_rawarith` | 拆分。另有只返回整数的离线执行子集 |
| `ldebug.c` | 调试栈、局部变量、源码定位、钩子和错误描述 | `src/c_api/debug.rs`、`src/core/ldebug.rs`、`src/core/lhooks.rs`、`src/core/ldo.rs`、`src/core/lvm.rs`、`src/core/ltm.rs`、`src/c_api/shim/hooks.inc` | `luaG_getfuncline`、`lua_getstack`、`rs_getinfo`、`lua_sethook`、`luaG_errormsg` | 拆分。运行时调试主要在 `lhooks.rs` |
| `lfunc.c` | 闭包、原型、上值捕获和待关闭变量 | `src/c_api/upvalue.rs`、`src/core/upvalue.rs`、`src/core/lfunc.rs` | `luaF_newproto`、`luaF_newLclosure`、`luaF_findupval`、`luaF_closeupval`、`luaF_close` | 主模块。区分离线和运行时原型 |
| `lgc.c` | 增量与分代回收、弱引用、屏障及终结器 | `src/core/lgc.rs`、`src/core/lgcparams.rs`、`src/core/ltable.rs` | `Heap`、`luaC_step`、`luaC_fullgc`、`young_collection`、`run_finalizers`、`clear_weak` | 拆分。回收阶段与对象组织采用本地模型 |
| `lmem.c` | 分配器、扩缩容、分配失败时的恢复 | `src/core/lmem.rs`、`src/core/lgc.rs` | `Allocator::resize`、`Vector`、`ProtoSlice`、`try_alloc`、`full_collection` | 拆分。离线数据也使用 Rust 容器 |
| `lobject.c` | 数值解析、基础运算、格式化、块名和参数编码 | `src/core/lobject.rs`、`src/core/lgcparams.rs`、`src/core/lhooks.rs`、`src/libs/lcheck.rs`、`src/c_api/shim/check.inc` | `luaO_str2num`、`luaO_rawarith`、`luaO_tostringbuff`、`chunk_id`、`rs_aux_format` | 拆分。GC 参数与格式化分别实现 |
| `lstring.c` | 字符串分配、驻留、哈希、外部字符串及用户数据 | `src/core/lstring.rs`、`src/core/luserdata.rs` | `StringTable`、`luaS_hash`、`luaS_newlstr`、`luaS_newextlstr`、`luaS_newudata` | 拆分 |
| `ltable.c` | 数组与哈希存储、读写、长度和遍历 | `src/core/ltable.rs` | `Table`、`Node`、`luaH_get`、`luaH_set`、`luaH_next`、`luaH_getn` | 主模块。哈希组织和扩容采用本地模型 |
| `ltm.c` | 元方法、元表事件、变参布局与访问 | `src/core/ltm.rs`、`src/core/lvm.rs` | `luaT_init`、`luaT_gettmbyobj`、`luaT_trybinTM`、`luaT_adjustvarargs`、`luaT_getvarargs` | 拆分。也承接 VM 的表访问快慢路径 |

## 标准库

| 官方文件 | 主要作用 | Rust 主要文件 | 关键入口或替代模型 | 对应范围 |
|---|---|---|---|---|
| `lbaselib.c` | 基础函数、受保护调用、加载和垃圾回收接口 | `src/libs/lbaselib.rs`、`src/c_api/shim/base.inc` | `luaopen_base` 经 `rs_base_open` 注册，`evaluate` 分派 | 拆分 |
| `lcorolib.c` | 协程创建、恢复、挂起、包装和关闭 | `src/libs/lcorolib.rs`、`src/core/lresume.rs`、`src/c_api/shim/coroutine.inc` | `luaopen_coroutine`、`rs_co_run`、`auxresume` | 拆分 |
| `ldblib.c` | Lua 可见的调试库、检查、钩子和回溯 | `src/libs/ldblib.rs`、`src/libs/traceback.rs`、`src/core/lhooks.rs`、`src/c_api/shim/debug.inc` | `luaopen_debug`、`rs_db_open`、`getinfo`、`sethook`、`traceback` | 拆分 |
| `liolib.c` | 标准流、文件句柄、行迭代、读取、写入和关闭 | `src/libs/liolib.rs`、`src/libs/loslib.rs`、`src/c_api/shim/io.inc` | `luaopen_io`、`rs_io_module`、`luaL_Stream`、`close_handle` 和宿主标准 I/O | 拆分。依赖宿主 C 库 |
| `lmathlib.c` | 数学、整数转换和随机数 | `src/libs/lmathlib.rs`、`src/c_api/shim/math.inc` | `luaopen_math`、`rs_math_open`、`evaluate`、`RanState` | 拆分 |
| `loadlib.c` | 包查找、模块缓存、Lua 与本地动态库加载 | `src/libs/loadlib.rs`、`src/libs/loadfile.rs`、`src/c_api/shim/package.inc` | `luaopen_package`、`require_module`、`lua_searcher`、`native_searcher`、`dlopen` | 拆分。可见实现面向 Unix |
| `loslib.c` | 日期时间、环境、文件操作、命令和退出状态 | `src/libs/loslib.rs`、`src/c_api/shim/os.inc` | `luaopen_os`、`rs_os_open`、`os_time`、`os_date`、`exec_result` | 拆分。依赖宿主 C 库 |
| `lstrlib.c` | 字符串变换、模式匹配、替换、格式化及打包 | `src/libs/lstrlib.rs`、`src/c_api/shim/string.inc` | `luaopen_string`、`rs_string_open`、`Matcher`、`gsub`、`Layout` | 拆分 |
| `ltablib.c` | 表构建、插入、移动、拼接、排序及解包 | `src/libs/ltablib.rs`、`src/c_api/shim/table.inc` | `luaopen_table`、`rs_luaopen_table`、`move_range`、`quicksort` | 拆分 |
| `lutf8lib.c` | UTF-8 编码、解码、偏移和遍历 | `src/libs/lutf8lib.rs`、`src/c_api/shim/utf8.inc` | `luaopen_utf8`、`rs_luaopen_utf8`、`decode`、`offset`、`codes` | 拆分 |

## 对外头文件

| 官方文件 | 主要作用 | Rust 主要文件 | 关键入口或替代模型 | 对应范围 |
|---|---|---|---|---|
| `lua.h` | 公开 C API、回调、状态码和调试结构 | `src/c_api/include/lua.h`、`src/ffi/lua.rs`、`src/ffi/bridge.rs`、`src/core/lapi.rs`、`src/core/lhooks.rs`、`src/core/lstate.rs` | `lua_CFunction`、`lua_Reader`、`lua_Debug`、`lua_State` 等分别定义 | 头文件一致。Rust 声明和实现分散 |
| `lauxlib.h` | 辅助 API、缓冲、注册项和流结构 | `src/c_api/include/lauxlib.h`、`src/libs/lbuffer.rs`、`src/libs/lregister.rs`、`src/libs/liolib.rs` | `luaL_Buffer`、`luaL_Reg`、`luaL_Stream`。`luaL_loadfile` 由宏转到 `luaL_loadfilex` | 头文件一致。宏不单独计为导出符号 |
| `luaconf.h` | 数值模型、路径、平台配置及兼容开关 | `src/c_api/include/luaconf.h`、`src/ffi/lua.rs`、`src/libs/loadlib.rs`、`src/cli/readline.rs` | Rust 固定 `lua_Integer` 为 `i64`、`lua_Number` 为 `f64`，平台分支另行实现 | 头文件一致。未见全部宏配置联动到 Rust |
| `lualib.h` | 十个标准库入口和加载位掩码 | `src/c_api/include/lualib.h`、`src/libs/lregister.rs`、`src/c_api/shim/register.inc` | `luaL_openlibs` 是调用 `luaL_openselectedlibs` 的宏，位序在 `STANDARD_LIBS` | 头文件一致。库入口另见标准库表 |

## 内部头文件

| 官方文件 | 主要作用 | Rust 主要文件 | 关键入口或替代模型 | 对应范围 |
|---|---|---|---|---|
| `lapi.h` | API 栈顶、参数检查与锁钩子宏 | `src/core/lapi.rs`、`src/core/lstate.rs` | `check_stack`、`set_top`、`index` 和各调用点的检查 | 部分。未见可配置的 `lua_lock`、`lua_unlock` 宏接口 |
| `lcode.h` | 生成器操作、指令构造、标签与回填约定 | `src/core/lcode.rs`、`src/core/lparser.rs` | `FuncState` 的 `abc`、`abx` 和解析器的 `patch`、`branch` | 拆分 |
| `lctype.h` | 字符类别与大小写辅助宏 | `src/core/llex.rs` | ASCII 字节谓词及 `alpha`、`whitespace` | 替代。未见 `LUA_USE_CTYPE` 切换层 |
| `ldebug.h` | 行号索引、调试事件、错误辅助约定 | `src/core/ldebug.rs`、`src/core/lhooks.rs`、`src/core/ldo.rs`、`src/core/lcode.rs` | `luaG_getfuncline`、`Hooks`、`luaG_errormsg` 和行表生成 | 拆分 |
| `ldo.h` | 栈调整、调用、保护和恢复内部接口 | `src/core/ldo.rs`、`src/core/lresume.rs`、`src/core/lstate.rs`、`src/ffi/bridge.rs` | `CallStack`、`Activation`、`MAX_C_CALLS` 和栈索引 | 拆分 |
| `lfunc.h` | 原型与闭包分配、上值查找和关闭约定 | `src/core/lfunc.rs` | `CClosure`、`LClosure`、`UpVal`、`luaF_close` | 合并到实现模块 |
| `lgc.h` | 回收阶段、标记、写屏障和参数宏 | `src/core/lgc.rs`、`src/core/lgcparams.rs`、`src/defs/lobject.rs` | `Phase`、`Mode`、`Heap`、`GcParams`、`GCObject` | 替代。未逐位比较内部标记布局 |
| `ljumptab.h` | 供 C 虚拟机使用的标签跳转表 | `src/core/lvm.rs` | `dispatch` 以 Rust 分支和操作码区间处理指令 | 替代。未见 C 标签地址表 |
| `llex.h` | 词法状态、保留字、记号和预读 | `src/core/llex.rs`、`src/core/lparser.rs` | `LexState`、`Token`、`Symbol`，预读状态在 `Parser` | 拆分 |
| `llimits.h` | 基本类型、限制、断言和数值操作宏 | `src/ffi/lua.rs`、`src/core/lobject.rs`、`src/core/lstate.rs`、`src/core/ldo.rs`、`src/core/lparser.rs` | 类型别名、`MAX_C_CALLS`、`MAXVARS`、数值转换和显式溢出处理 | 替代。没有集中式 C 宏层 |
| `lmem.h` | 分配尺寸检查、向量分配和释放接口 | `src/core/lmem.rs`、`src/core/lgc.rs` | `Allocator`、`Vector`、`ProtoSlice`、`try_alloc` | 拆分 |
| `lobject.h` | 带标签值、栈槽、GC 头及对象结构 | `src/defs/lobject.rs`、`src/core/lfunc.rs`、`src/core/lstring.rs`、`src/core/ltable.rs`、`src/core/luserdata.rs` | `Value`、`TValue`、`StackValue`、`GCObject` 及各对象的专用类型 | 拆分。内部对象按本地模型实现 |
| `lopcodes.h` | 操作码枚举、指令位域和参数读写 | `src/defs/lopcodes.rs`、`src/core/lcode.rs`、`src/core/lparser.rs` | `Instruction`、`Decoded` 和构造方法。已核对 85 个数值编号 | 拆分。模式表另见 `lopcodes.c` |
| `lopnames.h` | 操作码助记名 | `src/defs/lopcodes.rs` | `opcode_name` 按编号返回名称，已核对 85 项名称 | 替代为 Rust 映射 |
| `lparser.h` | 表达式描述、局部声明、标签及函数状态 | `src/core/lparser.rs`、`src/core/lcode.rs` | `Exp`、`Flow`、`Local`、`Scope`、`Label`、`FuncState` | 拆分 |
| `lprefix.h` | 系统头预处理、文件偏移宽度和平台特性选择 | `src/c_api/shim/protect.c`、`src/libs/liolib.rs`、`src/libs/loadfile.rs` | Linux 特性宏、目标平台 `cfg_attr` 与文件函数链接名 | 部分。未见覆盖全部平台的统一前置头 |
| `lstate.h` | 线程、共享状态、调用帧和栈字段 | `src/core/lstate.rs`、`src/core/ldo.rs`、`src/core/lresume.rs`、`src/core/lgc.rs` | `lua_State`、`CallInfo`、`Coroutine`、`SharedHeap` | 拆分。C 内部状态结构没有逐字段映射 |
| `lstring.h` | 字符串种类、长度阈值、驻留和分配接口 | `src/core/lstring.rs`、`src/core/luserdata.rs` | `TString`、`StringTable`、`MAXSHORTLEN`、`luaS_newudata` | 拆分 |
| `ltable.h` | 表节点、快速查找和读写约定 | `src/core/ltable.rs`、`src/core/ltm.rs` | `Node`、`luaH_getint`、`luaH_getshort` 与元方法回退 | 拆分 |
| `ltm.h` | 元事件、方法分派和变参帧接口 | `src/core/ltm.rs`、`src/core/lvm.rs` | `FrameLayout`、`luaT_gettmbyobj`、`luaT_callTM`、`luaT_adjustvarargs` | 拆分 |
| `lundump.h` | 块头标识、版本与装载导出约定 | `src/core/ldump.rs`、`src/core/lundump.rs` | `HEADER`、`BinaryChunk::encode`、`BinaryChunk::decode` | 拆分。当前实现使用固定块头和小端字节序 |
| `lvm.h` | 转换、比较、表访问快慢路径与执行入口 | `src/core/lvm.rs`、`src/core/ltm.rs`、`src/core/lobject.rs`、`src/core/ltable.rs` | `exact_integer`、`luaV_equalobj`、`luaV_fastget`、`luaV_fastset`、`luaV_finishset`、`luaV_execute` | 拆分 |
| `lzio.h` | 输入流类型、读取接口和缓冲约定 | `src/core/lzio.rs`、`src/ffi/bridge.rs` | 切片、补充数据回调、`Zio` 与 `ReaderBuffer` | 替代。未照搬 `Mbuffer` 宏 |

## 辅助层与核对边界

- `lauxlib.c` 的 C 入口还分布在 `src/c_api/shim/check.inc`、`src/c_api/shim/auxmeta.inc`、`src/c_api/shim/buffer.inc`、`src/c_api/shim/register.inc`、`src/c_api/shim/userdata.inc`、`src/c_api/shim/debug.inc` 和 `src/c_api/shim/os.inc`。例如 `luaL_loadfile` 是宏，加载逻辑在 `luaL_loadfilex`。不能把每个宏都当作一个需链接的同名函数。
- `src/c_api/shim/protect.c` 和各 `.inc` 包含受保护的回调与公开入口，部分变参、格式化和缓冲辅助操作也保留在 C 层。Rust 和 C 两侧的函数名可能不同。
- 需要优先单独核对的项目包括中断与自定义调试钩子交互、非 Unix 平台配置、自定义锁钩子及指令模式判定。集中式内部表或宏缺席时，应继续核对各使用点的实际行为。
