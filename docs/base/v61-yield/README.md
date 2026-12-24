# V6.1 实验记录与复算说明

这是一组 Linux 研究数据。不要对生产源码运行 isolate.py。它只服务于一次性实验副本，假设输入可信，尚未验证公开 C API 的任意重入与重绑。没有在正式 VM 中引入实验开关。

## 离线检查

在资料目录用 Python 3 运行以下脚本。无需构建，也不要执行采集程序。

    python3 summarize.py
    python3 stats.py
    python3 restats.py
    python3 pairsummary.py
    python3 compare.py
    python3 isostat.py
    python3 finalstats.py

- matrix/4201、4202 每批 12 轮，main 和 v5 均为同一个 613r，old 为冻结 V5。summarize 依次输出相对 C、同构建、V5 的配对中位比。chain.csv 的 v5 表示 613r。
- samples、repeat、paired 均在 613r 与官方 jump 间配对。r 与 a 是同一二进制。stats 和 restats 的单项输出依次为 Rust 与 C 每操作 CPU 纳秒、配对差、各端每操作 Ir。双项输出为净差及其 95% 区间、A/A 绝对差最大值。paired 用 7 个子轮的中位数稳定样本，比较每次挂起与每八次挂起。batch 与 each 存在取模和分支差异，不能单独作为因果依据。
- modes 在 c36688b 的 full 与 rust-api 间比较。full2 与 full 同构建。pass 行仅比较 full 的外部 C 与 Lua。compare 的最后两列为各配置 Ir，未采集值标为 nan，实际覆盖范围见 modes-ir.csv。
- iso 和 confirm 以同一个 full 实验宿主开关对照。off 和 aa 同一入口。每轮各角色 3 个子轮取中位。isostat 和 finalstats 列为批次、用例、off/on/C 每操作纳秒、配对节省纳秒、95% 区间上下界、A/A 最大绝对差、on/off、on/C、获胜轮数。12 个样本用最近秩法的 P95 为最大值。按完整轮配对重抽样 10000 次，种子 1。wall 为完整子进程墙钟纳秒，包含加载，仅作诊断。纳秒来自脚本 os.clock 的 CPU 秒数折算。各组独立判断，不拼接。
- Ir 为 Valgrind 3.24 Callgrind 进程总量在 8104 与 104 次之间的差除以 8000。ir.csv 与 modes-ir.csv 含符号独占计数，PROGRAM TOTALS 单独取值，不与符号相加。不是硬件计数。短样本包含启动噪声，按近似值解读。

## 构建身份和限制

Intel Xeon Platinum 8573C，Linux x86-64，Rust 1.100.1，Lua 5.5.1。hashes.txt 保留原始摘要。采集脚本中的绝对路径仅用于还原实验记录，换环境需要替换路径。probe.so 和字节码不随包提供。probe.c 使用官方头文件，以 gcc -shared -fPIC -O2 编译。probe.lua 与 host.lua 分别由官方 luac -o 产生 probe.lc 和 host.lc。host.rs 只允许嵌入当场由可信相容编译器生成的完整产物。

S1 使用 ef2682a 的 tools/v6_chain_time.py 和 tools/v5_matrix.py，固定 CPU 2。S2 使用 CPU 3 或 2，Callgrind 用 CPU 1。独立临时目录从 c36688b 导出 src、Cargo.toml、Cargo.lock、build.rs、rust-macros、examples、tests/native_bytecode.rs，只将库输出限制为 rlib。build.sh 编译同源码两种宿主。isolate.py 在该临时目录上应用实验改动，iso.sh 编译第三个宿主。仅用普通 release，panic=abort，未启用 PGO。实验比较不代替正式 CLI 性能和 ABI 验收。iso 的 C 使用 probe.lc，确认批 confirm 改为与 Rust 相同的 host.lc，C 预加载一个空 bench 模块，仅用于满足计时前 require，不调用其函数。计时区包括协程建立和结束检查，按操作数摊销。

初轮背景任务与构建存在部分重叠，时钟波动大。repeat 及 paired 仅作敏感性检查。iso 尾部与计数采集有交叠。confirm 独立运行，无并发构建或计数。对照中普通 Lua 由相同调用点执行。开关只对内建 yield 生效，未改变用户程序。不能据此推断单独一条 longjmp 的耗时或某个 CPU 事件。
