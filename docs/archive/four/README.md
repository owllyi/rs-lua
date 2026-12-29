# rs-lua 自有负载四方复测

工作目录独立于仓库。本包不含外部解释器、第三方库、完整依赖或本机路径脚本 sample.lua。cases.lua 与 run.py 来自 owllyi/rs-lua 的 09e398f，沿用 24 个核心、8 个外部库、4 个压力用例，负载函数、预热种子和计时循环不变。bench.py 在计时循环外用管道同步替换计时与打印。各程序在计时前完成启动、脚本装载、库加载、一次预热和显式 GC。compile 用例自身运行时的编译工作仍在计时之内。

- C 为归档官方 Lua 5.5.1。rs 为 ac707d4 对应普通 Full Release，与 V11 所用 base 摘要相同。rust 为 javerik/rust-lua v2.1.0，790b7863a5458614b99c37a7963fa3cbc870f2c1。omni 为 ianm199/omnilua v0.7.6，d3903c3a35cce7550c7f380207eac0f905b9e324。两份外部源码均未修改，cargo +1.100.1 build --release --locked --manifest-path 指向各 CLI 的 Cargo.toml。按各项目正常发布配置构建，未启用 JIT 或 PGO。omni 设置 OMNILUA_VERSION=5.5，每次核对 _VERSION。项目配置不同，结果反映所测二进制表现，无法直接归因于某种语言特性或优化技术。
- 外部同一计时器读取 Linux 子进程 CPU 时钟，墙钟用 perf_counter_ns 同时测量。结束信号发出后，子进程等待确认，避免进程先退出。主指标排除调度等待，包含一次管道读取、末尾打印和刷新等少量固定开销。各引擎内置 os.clock 实现有差别，故不直接混用。运行环境 AMD EPYC 9V74，Linux x86-64 云容器，顺序执行，批次 CPU 2、3、3、2。不同批次不代表不同机器。
- 先用 C 校准固定循环次数，目标 15 ms，实测因负载和环境而异。四个角色全部核对预热与校验和后才计时。每批 6 轮，每轮 6 角色，C 和 rs 各重复一次。按每批、每个用例随机化 Williams 方阵。无按耗时删样。每项 24 轮，四个实现各 24 个配对观测，重复程序在每轮先取几何平均。每项取同轮对数比的中位数，再按各项等权几何平均。组间直接配对列单独计算，不能直接用两个中位数相除还原。36 项等权参考与原套件的 extended 口径不同。重复误差是相同文件两次的配对偏差，不能当成通用置信区间。
- data/time.csv 是原始记录，meta.json 含摘要、库及工作量。cpu_ms.csv 和 wall_ms.csv 均为无量纲耗时比，C=1。rs_rust 等为直接同轮比，Cnoise、rsnoise 为重复角色除以第一次，数字后缀为四个批次。运行 python3 -B results.py 复核网格、顺序和校验和并重算。复跑需在新目录备齐 bin/C、bin/rs、bin/rust、bin/omni 及原有外部库包，将 A 指向含 pack 的目录，创建空 data，使用相同逻辑 CPU 或相应调整，先 python3 -B bench.py 再 python3 -B measure.py。
