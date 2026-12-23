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
