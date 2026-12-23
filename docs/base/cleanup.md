# C22 交叉审查与清理台账

代码为 `rewrite/c-lua-551-base` 的 `8f01d4384af45dbc105409b472cb6640cdee1bc9`，树对象 `059a4ed8a35ad1463f1147e2dcc6d6a45a9a7e50`。下文的 C 均为 Lua 5.5.1。版本间不累加测试数量和长测时间。

## 审查口径

以 9460818 为起点，追溯 src、rust-macros、Cargo.toml、build.rs 全部 39 个历史提交，另查构建工具和初始导入内已有的优化。下面按机制分组，每个历史提交都列出。脚本只能检查来源、已知标识和证据覆盖，不能证明没有任何未知捷径。独立审查中的反例比搜索命中数更重要。

|历史提交与位置|旧机制及触发条件|C 对应位置|处置|验证证据|复审结论|
|---|---|---|---|---|---|
|5aa24a6，lvm、ltm、libs|整数独立解释器、识别元方法字节码、内置函数地址直调、强制内联|lvm.c luaV_execute，ltm.c luaT_callTM，ldo.c precallC|75f2d83、6249a7c、388ad3c 移除，Dispatch 名称只保留接口兼容|b01、tm_call、hook_fetch、nm|单一执行入口|
|5aa24a6，lstrlib、lutf8lib|按短串长度、单字节针和成批字符跳过扫描|lstrlib.c lmemfind 675–694，lutf8lib.c byteoffset 181–224|6249a7c、29fff53 还原普通搜索和逐字符移动|vm_string_boundaries、utf8lib、stringlib|已移除，记录减速|
|5aa24a6，ldump、lapi、protect.c|128 字节写队列，前八槽稠密去重后转为私有哈希|ldump.c dumpBlock、dumpString、luaU_dump 291–307|5de979c、20edf48、8f01d43 改逐块保护、以栈上 Lua 表保存序号|dump_blocks、dump_reentry、dump_anchor|运行时两端共用表，离线 Proto 编码无 VM|
|5aa24a6，lfunc/text、lundump|常量登记、额外向量化预扫|lcode.c addk，lparser.c close_func，lundump.c loadCode|保留每函数常量表和临时持根，5de979c 只检查一次首个非法操作码|二进制互换、vm_loadkx、错误脚本|保留输入检查，已移除预扫|
|a71add3，Cargo.toml|版本与说明变更|无执行分支|核对特性与包信息|构建矩阵|无待删除路径|
|e7c610b、4b1e0c9、c1523ff，表、GC 与 VM|短列表、位运算批处理、八槽标记、跳过重复写屏障、叶调用接受多余参数|lvm.c SETLIST、OP_BAND 至 OP_SHR，lgc.c traversetable 和 luaC_barrierback_|ff70fa8、404708f、35b0b28、042d3b2、9a443a5 取消额外批处理与旁路|vm_lists、vm_arith、gcweak、list_retry|按表结构和 GC 条件处理|
|7cf68e7、33785b8、fa3cdeb、5a1aec8，lstrlib|重复四字节集合、字符类、反选范围与长串成员缓存|lstrlib.c match_class、matchbracketclass、str_find_aux|6249a7c、29fff53 回归普通匹配|pm.lua、strings.lua、stringlib|已移除|
|b0c8703、5aa24a6，lstring、ldblib|单字节命中特化、已知长度字段名跳过压栈|lstring.c luaS_newlstr、luaS_new、luaS_clearcache，ldblib.c settabss|c5f50e7、7d3e0ba 统一字段持根，缓存按官方保留存活项|debug_thread_retry、string_cache_live|保留官方 53×2 缓存|
|024c19e、68de0a7、c2d3f76、f5d9dce，lvm|前缀运行、连续 MOVE、条件跳转、访问器与逻辑非识别|lvm.c vmfetch、MOVE、NOT、TEST|ff70fa8、0e3b709 删除替代执行器|vm_values、vm_control、vm_fetch|统一取指|
|80714b2、7806557、e310591、f4859f3，lvm|借参数填充省略 LOADNIL，叶函数结果复用，前缀数组访问及常量运算|lvm.c LOADNIL、GETI、RETURN1，ldo.c luaD_poscall|ff70fa8、0e3b709、a36d052 删除形状特化|vm_values、vm_return、vm_tables|只保留官方操作码分支|
|53cb4b7、2b993f9、78a8070、89ae589，lvm、ldo|带守卫的额外读表、按载荷取键、跳过探测和重复调用内联|lvm.c GETFIELD、CALL、TAILCALL，ldo.c luaD_precall|ff70fa8、0e3b709、75f2d83、2a5c513 将入口和准备次序归一|vm_tables、tail_preflight、vm_activation_trace|保留 tag 与槽位布局的必要适配|
|76b5866、2a851c9，profile|短键计数与前缀退出诊断|无执行等价物|9c59fc9 清前缀计数，vm-profile 仅观测|all-features 检查，普通 full 无计数|不参与选路|
|ff70fa8、6ef34b9、0e3b709、b5e286e、a36d052，lvm、ldo|旧 VM 清理、驻留帧、入口和钩子行号分离|lvm.c startfunc、returning，ldebug.c luaG_traceexec|C2、C5、C7、C13、C16 复核，帧用偏移表示|hook_returns、vm_fetch、first_frame|保留必要的重定位语义|
|38d5e16、9c59fc9、9d4c038、e456b3b、2204224、8ed5e7a，execute、ldo|尾调用、迭代、钩子恢复、压退帧、返回数量与状态写回|lvm.c VARARGPREP、TFORCALL、RETURN0/1，ldo.c luaD_poscall|C10–C22 逐组修正，d668d31 维护帧栈顶，f6f631d 先搬结果再退帧|vm_iteration、vm_activation_trace、hook_grants、y_unwind|保留 C 自有零与单结果分支|
|db7ed3a、8817d76，lfunc、lundump、lhooks|加载期证书允许跳过 CALL 范围检查，另有钩子挂起标记|lvm.c CALL，ldebug.c luaG_traceexec|75f2d83 删除证书，6e53418、8a09d00 按帧保留恢复标志|字节码互换、vm_control_trace|无证书回退通道|
|bfee55f、9460818，lfunc、lstate|保存裸槽地址并在扩栈后修复|ldo.c correctstack，lfunc.c luaF_findupval|f458657 改为所有者与槽位描述|upvalue_relocation、vm_open_upvalues|保留跨分配安全适配|
|5aa24a6、1bf8ba6，tools、构建入口|负载训练和专用构建配方|不属于官方运行时|9a6343f 从本分支移除训练入口，比较工具仅接收外部二进制|release 构建日志和二进制指纹|普通构建，无 PGO|

## 交叉审查如何发现失配

静态复核对照了 7b2fc2d、20edf48 和 8f01d43。独立审查者只读代码，运行证据来自本次本地执行。下面三项均先在改动前的版本复现，再验修复。它们不会改变普通调用基准的热路径成本。

|场景|旧实现实测|C 与新实现|证据与边界|
|---|---|---|---|
|构造调试选项触发终结器，终结器用 debug.setlocal 替换函数参数|29fff53 返回旧函数|重读并返回新函数|tests/vm_debug_reread.lua，ldblib.c 154–160，src/libs/ldblib.rs 的 getinfo_inner 与 collect_info。变更后的函数也须单独持根|
|同地址再次压入仍在栈上的长字符串|29fff53 在完整回收后返回不同地址|增量与分代两种模式均复用原对象，改写同一输入缓冲区后按内容区分|tests/c/string_cache_live.c，src/core/lgc.rs 的 atomic 在最终标记后、释放前替换死亡项。缓存不会阻止回收|
|仅有一个函数时首个 lua_dump 写回调|20edf48 栈高 1，栈顶是函数|栈高 2，栈顶是表。无拒绝或拒绝一次都写 35 块，连续拒绝两次时零回调并返回 LUA_ERRMEM|tests/c/dump_anchor.c，src/core/ldump/live.rs 的 encode_host。两种 GC 各 140 次嵌套回调恢复或重新抛出，dump_large 的完整和剥离字节分别为 121603、96080，与 C 一致|

另将 C 帧期望返回数写入 CallInfo，先搬移结果，再恢复调用者。Activation 仍保留跨宿主和续体的完整数量。理由是返回 Lua 调用边界时对应 Lua 帧可能已经弹出。控制流探针采样 Lua 帧，C 帧部分依靠源码顺序、返回钩子和续体对照，不声称有完整逐指令 C 帧快照。

### 持根与错误处理

- 源码 [ldump/live.rs](../../src/core/ldump/live.rs) 在首个 writer 前建立 Lua 表。函数和表同时登记在 [active.rs](../../src/core/active.rs) 的同步作用域内。GC 在标记和原子重扫时枚举它们。跨回调只借用独立、不可变的原型数组与字符串数据。回调完成后重新借用状态。固定字节码缓冲区必须由宿主保持存活、只读。
- [protect.c](../../src/c_api/shim/protect.c) 在每块保护 writer。拒写后不再回调，仍处理字符串登记的潜在分配失败。非空指针的零长记录与 NULL EOF 分开。异常在 C 内捕获，Rust 结束作用域后才由 C 传播。EOF 已无后续原型或表解引用。
- 公开 C 入口与 Rust API 共用运行时。纯离线 Proto 的输入是自有数据，不具备 lua_State，仍使用普通字节向量和字符串映射。它不能替代或绕过运行时解释器。CLI 中断、损坏字节码边界、栈重定位、错误返回、GC 根和 ABI 屏障仍是实际实现差异。

## 可重复核验

从仓库根目录在 Linux x86-64 运行。LUA_SRC 指向按 [校验和](lua551-source.sha256) 固定并已构建的官方源码目录。需要 Python 3、GNU nm、C 和 Rust 工具链。指令复测另需 Callgrind 和 Lackey。下列检查不启动 CI。

```sh
make check-base-frames LUA_SRC="$LUA_SRC"
make check-base-strings LUA_SRC="$LUA_SRC"
make check-base-coverage LUA_SRC="$LUA_SRC"
python3 -B tools/base_audit.py "$LUA_SRC"
python3 -B tools/base_ir.py --breakdown "$LUA_SRC/luac" "$LUA_SRC/lua" target/release/lua
```

对应 [85 项源码入口](opcodes.md)、[实际计数表](29fff53-opcodes.csv) 与 [本次两批动态指令](8f01d43-ir.txt)。8f01d43 再生的计数表与 29fff53 逐字节相同。83 种由逐指令钩子直接观察，VARARGPREP 由官方入口反汇编和首个钩子 PC 验证，EXTRAARG 由 6 次 LOADKX 和下一 PC 加二验证。后两项的证据不能解释成独立取指。各实现的错误、恢复和状态对照沿用 C17–C21 数据，再复测变化的链路。覆盖入口不代表穷举输入。

## C22 验证结论

独立复核在 7b2fc2d 提出四组阻断，20edf48 复核确认已处理，并发现写出字典仍与上游不同。8f01d43 的末次定向复核确认这一阻断也已关闭。**C 阶段 22 批代码与定向复核已完成，可以进入 D。** 未发现仍须在 C 阶段删除的已知优化。这个结论只覆盖登记与复核范围。

|检查|8f01d43 的本机结果|
|---|---|
|接口与构建|无接口 43、Rust API 137、C API 54、双接口 135 项通过。Rust API 和双接口分别另过一项官方字节码互换。全特性编译检查及格式检查通过|
|运行时|28 个主宿主和 8 个额外宿主、17 个 Lua 场景、26 个选定官方脚本、35 条续体链和 864 个线程保留用例通过|
|内容对照|算术 10,092 条，控制流 8,500 条，字符串 31,680 条。另有 805 与 1,440 条状态及挂起轨迹一致|
|独立诊断构建|api.lua 全文输出和 177,683 个驱动事件相同，2,826 次堆图检查通过|
|内存检查|48 个发布构建和 2 个诊断构建的定向 Memcheck 零报错。不能据此保证全部内存安全|
|复现限制|磁盘空间不足曾使并行测试链接失败。已按目标分批重新构建并核对四种模式每个模式的 18 个集成测试目标，失败的构建未计入通过数|

D 仍需同版独立完整 all.lua、ABI 和动态库、故障注入、内存安全审查、Windows、12 项计时与 86,400 CPU 秒长测。补测 writer 重入期间参数槽被改写的持根边界。E 归档恢复尚未执行。此提交未冻结、未发布，未并入 main。
