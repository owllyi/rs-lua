# V5 Linux C 宿主兼容性复测

## 口径

Rust 1.100.1，普通 release，关闭默认特性，只开 c-api。取 Makefile 的 HOSTS 与 check-p0-hosts 并集，去重后 101 个。按 reference 和 test 规则以相同 C 编译参数及项目头文件各自链接官方 Lua 5.5.1 liblua.a 与 V5 librs_lua.a。依次重用一个可执行文件，每次限制 90 秒。退出码与标准输出分开判断。额外执行 V5 package_dl --deferred。此处未跑整个 make check。

## 初次对照

c1b3aa3 上官方端 101 项都正常退出。V5 92 项正常退出，9 项失败。error_slots 虽然正常退出，输出仍与参考不同。五份公开头文件与上游逐字节相同。nm -g --defined-only 筛选 lua_、luaL_、luaopen_ 前缀，两份静态库的 157 个符号名集合相同。符号名不能单独证明 ABI 兼容。CLI 加载 pkgprobe.sub 通过。

## 已修复

- dea271b 对齐 lapi.c 的 lua_concat。零操作数只压入空字符串，正数才触发 GC 检查。concat_retry 的空串、恢复、增量和分代分配失败用例通过。
- 269fb02 对齐 ldebug.c 的 luaG_errormsg。让错误处理器先看到原对象，在栈顶原位替换 nil，未捕获协程错误与 panic 也执行转换。error_slots、panic、errhandler、e01、y01、y02 与 C 输出一致。

## 269fb02 全量复测

94 个正常退出。Makefile check 中 15 组指定输出对照有 14 组一致，emergency_intern 按原规则忽略 threshold 行。hook_error 在输出前断言失败。package_dl --deferred 正常退出。尚有以下失败，行号指向 tests/c 下的同名文件。

| 宿主 | 观察点 |
|---|---|
| emergency_load | 152，加载后调用未返回 LUA_OK |
| hook_error | 35，活动帧 ntransfer 不符 |
| intern_resize | 35，_ENV 导致额外分配 |
| resume_oom | 120，内存错误状态、结果数或栈高不符 |
| stacklimit | 65，异常栈上的百万槽 checkstack 失败 |
| y03 | 52，关闭过程中再次报错后的处理器调用或结果不符 |
| y_unwind | 63，恢复后的栈高或关闭计数不符 |

## 3a30de1 全量复测

对照 ldo.c 的 luaD_closeprotected，每次关闭尝试使用独立保护边界。在恢复调用帧之前，先处理关闭阶段新产生的错误。y03、y_unwind 均与 C 输出一致。全量复测 96/101 正常退出，仍失败的为上表前五项。15 组指定输出仍为 14 组一致。附表 v5-hosts.csv 保存各次退出码，134 表示断言中止，0 仅说明正常退出。纯 Rust 禁用 CC 与 AR 后复测 49 个库测试、9 个回调测试、9 个可恢复调用测试、2 个运行时契约测试，全部通过。双接口和 Windows 仍需对最终提交复测。

## 词法初始化与加载期写屏障

2674f5d 按 lstate.c 的 luaT_init → luaX_init 顺序，固定 _ENV 及 llex.rs 的保留字表，并在短字符串 extra 中记录从 1 开始的编号。intern_resize、emergency_intern、shutdown_order 与 C 输出一致。单独修正初始化后，emergency_load 仍在分代模式下失败。对文本缓冲区加载的第 4 次请求注入一次失败后，加载已成功重试，但根函数执行返回 LUA_ERRRUN。

d8f9918 在文本和二进制加载时为原型指向源名、常量、子原型、局部变量名和上值名的边补齐前向写屏障。构造期间的临时根能让原型存活，但紧急回收可以在写入完成之前将它晋升。新写入的年轻对象仍需按 lundump.c 的 luaC_objbarrier 规则通知收集器。未改变 GC 阈值或禁用分代回收。

emergency_load 在两种 GC、两种输入方式和三种加载模式的组合下全部满足宿主校验。V5 共 1916 轮，官方 2132 轮，各自报告零行为差异。分配轨迹仍不同，文本缓冲区为 110 对 138 次请求，普通二进制 reader 为 71 对 70 次。compiler_retry 分别为 344 和 364 轮。纯 Rust 禁用 CC 和 AR 后，49 项库测试和 4 项字节码测试通过，包含官方双向互换。

d8f9918 的 101 个 C 宿主中 98 个正常退出。剩余 hook_error、resume_oom 和 stacklimit。指定输出对照 14/15 一致，hook_error 仍中止。Memcheck 下重新跑完 emergency_load 全部 1916 轮，零错误，退出时堆占用为零。该结果仅覆盖这一宿主。

## 异常栈、Hook 与内存错误

- 94e4f91 对照 luaD_growstack，在首次超出上限时尝试配置错误处理区。请求本身返回失败，不授予请求的栈空间。已有错误处理区时禁止再次扩容。原先 stacklimit 的百万槽检查通过后，后续深度断言暴露了另一个差异。
- 7bc8081 在恢复调用深度前运行保护调用的消息处理器。此前处理器递归次数为 217，官方为 216。stacklimit、checkstack_api 和调用帧授权用例已分别复测。
- e62b3f5 在 Hook 异常退出时保留失败帧的 HOOKED、传递信息和 Hook 权限。正常返回执行清理，保护调用在恢复处还原权限。hook_error 以及 hook_fetch、hook_grants、hook_many、hook_returns、hook_reserve 的输出与 C 一致。
- 65e1676 修复宿主分配失败时提前压入错误消息的问题。此前只有两个参数的回调出错后返回四个槽，官方为三个。保留原操作数，由错误边界放入消息。该修改解决了 resume_oom 的回调部分。
- b6fddf9 让基础库 error 与 C API 使用相同的保留错误字符串身份判断。携带位置前缀的字符串与原消息不同，二者的错误码应分别为 LUA_ERRRUN 与 LUA_ERRMEM。

### 最终复测

b6fddf9 通过 100/101。原三项已正常退出，但 io_pressure 在读取器 OOM 时以 139 退出。读取器独立处理错误，不能假定栈顶已有消息。01f6956 让该保护边界从全局状态取得已保留的消息。复测结果如下。

- 仅 C API 普通 release 的 101 个宿主全部正常退出，额外 package_dl --deferred 成功。Makefile 指定的 15 组输出对照全部一致，emergency_intern 仍按原规则排除 threshold 行。未要求所有宿主的分配次数相同。
- Memcheck 独立运行 io_pressure、resume_oom、hook_error 均零错误且退出时堆占用为零。
- 01f6956 双接口调试构建的库、native_ffi、vm_frames 合计 69 项通过。b6fddf9 默认 Rust 模式库及线程、回调、恢复和运行时契约合计 74 项通过。后续删除一处未使用的导入，双接口 cargo check 通过。
- 本轮未计时，未验证 Windows、长测或完整的 make check。

## 7965371 三种接口回归

Linux x86-64，Rust 1.100.1。每种模式独立执行 `cargo test --offline --locked --no-default-features --features MODE --lib --tests --no-fail-fast -- --test-threads=1`。rust-api 144、c-api 58、full 142 项通过。rust-api 和 full 各有一项默认忽略，设置 LUA_SRC 为官方 5.5.1 src 后各自补跑 `--test native_bytecode official_binary_exchange -- --ignored --exact`，两次均通过。累计 346 次通过，包含跨配置重复项。

c-api 普通 release 构建，157 个 Lua 公开符号名与官方静态库集合相同。[101 个宿主](v5-hosts.csv)退出状态全为零，package_dl --deferred 通过。参考输出复用之前的官方 5.5.1 构建，已核对 tests/c、公开头文件及 Makefile 未变。101 个标准输出中 98 个逐字节一致。其余三项故障注入依赖各自的分配请求序列，输出统计不同。

|宿主|官方试验次数|V5 试验次数|内部判定|
|---|---:|---:|---|
|emergency_load|2132|1916|两端均 0 differences|
|compiler_retry|364|344|两端均 OK|
|register_retry|110|130|两端均 OK|

另按既有口径比对 7 份 dump 和 8 份调试相关输出，15 份均匹配，emergency_intern 排除 threshold 行。以上未证明分配行为完全一致，也未覆盖 Windows、私有 testC 或全部 ABI 行为。

## 私有探针复测 0e40bbc、11a7d35、578a069

使用 tools/official_gc.py、tools/official_api.py 和本地 Lua 5.5.1 测试发行包。脚本按仓库既有规则校验摘要、生成测试驱动。这里的完整脚本覆盖不等于支持全部私有测试库。

- 6ff217e 的 gengc.lua 通过，gc.lua 在 T.reallocstack(0) 报内存不足。原探针要求把物理容量缩到 top，低于活跃帧上界。0e40bbc 保留上界后，下一次宿主调用因 reserve 严格大于规则提前扩容，导致 gc.lua 第 746 行的延迟终结断言失败。11a7d35 在活跃帧上界外保留一个槽。该测试适配不改变正式构建的缩栈规则，也不宣称物理容量与 C 相同。
- api-probe,gc-param-probe 调试构建在未修改的 gc.lua 和 gengc.lua 中分别通过 77 和 99 个事件。userdata_ages 与 C 输出一致，--private 的 6 个片段通过。
- 6ff217e 与 11a7d35 的完整 api.lua 均在第 1304 行失败。官方测试驱动按 ltests.h 第 153 行给参考版设置 68000 槽，Rust 原为 1000000。578a069 在 official-api-full 目标的 api-probe 构建中显式设置 RS_LUA_LTESTS_STACK=1。仅同时具备该特性及环境变量时使用 68000。普通版本和公开 ABI 索引不变。完整 api.lua 第 1–1416 行输出及 177683 个驱动事件匹配，checkmemory 完成 2826 项。
- 修复前未通过 --whole-memerr。6ff217e 干净构建以及当前 stack-probe 构建都报状态 4。官方完成 22 组预算搜索，V5 最后完成 closure creation。将同一调试库用于 --memerr using-coroutines 片段可独立复现（第 261–268 行）。官方片段为 8 次分配、1330 字节，V5 尚未完成预算搜索。该失败在第 296 行的 T.reallocstack 之前。

### 9d0f246 协程内存错误复测

C Lua 5.5.1 的 luaB_auxwrap 最终调用 lua_error，lapi.c 第 1264 行按保留字符串对象的身份识别内存错误。V5 原先在关闭协程后统一返回 LUA_ERRRUN，导致受保护调用不能按内存错误继续预算搜索。现在复用 lua_State::error_status 检查栈顶，无需额外分配或压栈。

- stack-probe 调试库运行官方 memerr.lua 第 261–268 行，两端均为 8 次分配、1330 字节、1204 个事件。
- 仓库 tools/official_api.py --whole-memerr 完整执行第 1–309 行，两端均完成 22 组预算搜索。C 26585 个事件，V5 26623 个事件。通过代表脚本断言成立，不代表分配轨迹逐项相同。

### b513b8d 调用帧 ASan 验证

Linux x86-64，Rust 1.100.1，独立临时构建目录，调试配置关闭调试符号和增量编译。仅检测命令使用 RUSTC_BOOTSTRAP=1 和目标 RUSTFLAGS=-Zsanitizer=address -Cforce-frame-pointers=yes，未更改项目构建配置或重编标准库。默认 rust-api 和 full 各执行 vm_frames 19/19，单线程。full 的 CC 包装器额外传入 -fsanitize=address -fno-omit-frame-pointer，核实 protect.o 引用 __asan_init。首次 full 链接 CLI 时 ld 收到 SIGBUS，生成的测试程序单独运行通过。压缩临时文件并用 -j1 重跑完整 cargo test --test vm_frames 命令通过。仅覆盖上述测试，未覆盖独立 c-api 模式及完整官方测试集。

### f55f487 独立 C API 的帧检测

沿用上一节 Linux x86-64 Rust 1.100.1 检测配置，改为 --no-default-features --features c-api。使用同一构建中的 CLI 和静态库。CC 包装器给 protect.c 加入 -fsanitize=address -fno-omit-frame-pointer，nm 确认 protect.o 引用 __asan_init，CLI 定义此符号。宿主以相同检测选项编译，链接 Rust 工具链的 ASan 运行库。官方参考端未插桩。

运行 `bash tools/v5_asan_frames.sh "$LUA_SRC" "$EXE" "$LIB"`，20 个 Lua 脚本及 28 个 C 宿主均正常退出，标准输出与官方一致，未报告 ASan 错误。包含 LOADKX、算术和控制矩阵、重入、上值迁移、OOM、Hook 与协程。thread_storage 按独立 C 接口编译，未定义 RS_LUA_FULL。未覆盖所有官方脚本、Windows 或标准库内部插桩。后续约束见[调用帧设计](v5-frame-contract.md)。
