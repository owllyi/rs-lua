# V12 后续实验复现

主线 ac707d4，Rust 1.100.1，Full Release，锁定 Cargo.lock，无 JIT、PGO。每个补丁独立应用到同一基点。base 和 t 三布局沿用 V12 第一轮归档二进制，本轮重新计时。guard 在 t 的一参一结果 CALL 中，调用独立处理函数前先限定 LUA_VLCF。switch 同文件三模式，0 禁用、1 原判断、2 新判断，仍有共享的模式判断。a 只处理两浮点 ADD，m 只处理两浮点 MULK，am 同时启用。保留原始字节码和整数、混合、元方法路径，不做运行时指令改写。每个操作数只求值一次。布局17与83使用预先固定的链接器重排种子。

定时使用 Linux 子进程 CPU 时间，原始文件另存 wall。剔除启动、加载、预热和显式 GC，末端输出同步计入。每次新进程，不按耗时删点。MODE 实验在两个逻辑 CPU 2、3 上四批 24 轮，三模式各重复两次。独立构建每种布局两批 16 轮，8 个角色含双基线和官方 C Lua 5.5.1，Williams 平衡顺序。先按轮取基线耗时几何均值，再求候选/基线对数比中位数，按用例及布局等权几何汇总。负值表示耗时减少。base 与 repeat 的比值用于估计波动。两逻辑 CPU 不等于独立平台。额外 fp 和 mix 不计入 24 核心、8 库、4 压力。meta.json 仅沿用负载、输入库和校准次数，二进制摘要见 sha.txt。

重算运行 python3 stats.py switch test test17 test83 和 python3 combine.py。复测准备相应 bin 下程序，把 A 指向含 pack 的外部库目录，在新目录运行 bash test.sh 和 python3 -B measure.py，最后 python3 -B verify.py。test.sh 从 a 工作树读取仓库测试。构建命令见 build.sh，需按机器设置 D 及工作树路径，提供原基线和 t 补丁的匹配链接版本。程序只能串行运行，共用 sample.lua。未打包二进制或第三方依赖。

加长对照使用 confirm.py，默认布局的 base、guard、am 各两份，6 角色、4 批，每项 24 轮，循环数为此前 C 校准值的 1.8 倍。复测应在 verify.py 前运行，重算 stats.py 时增加参数 long。sensitivity.py 复核双基线、单基线、均值与去掉目标单项后核心结果。test 数据的 1 个候选角色每轮各执行一次，两份 base 在同轮取几何均值。test 中已包含 C，switch 和 long 另由 verify.py 检查 C 输出。门槛用例覆盖浮点非数、正负零、无穷大、整数回绕、混合类型、元方法、挂起恢复、调试钩子、两种 GC 和字节码加载。未执行全量 ABI、故障注入及跨平台套件。

t-disasm.txt 与 guard-disasm.txt 来自 GNU objdump -Cd 分析，能确认 guard 在调用 leaf 之前执行函数标签判断。lst 为官方 luac -p -l 对抽取的三个函数的反汇编，地址仅代表本机运行。不能据此判断具体处理器缓存或预测行为。
