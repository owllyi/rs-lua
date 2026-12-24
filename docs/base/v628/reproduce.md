## 复核

- 在干净基线依次应用 select.patch、reuse.patch，每次用 cargo build --offline --locked --release --features full --bin lua 构建并另存。V6 和 one 的文件哈希与 V6.24 一致。
- T 指向官方测试目录，执行 bash ../v627/check.sh select reuse，另以两版及官方 C 运行 collisions.lua。两版均通过官方 nextvar.lua、sort.lua、V6.19–24 的专项和审查输出核对。未测全量官方、Windows 或另两种 API 构建。
- verify.py . V6 one select reuse 核对 VM。trace.py 和 negative.py 各以 luac C V6 one select reuse 为参数，对相同官方字节码做 Callgrind 差分，方法同 V6.11。measure.py C V6 one select reuse 输出 ir.txt，summary.py 汇总 time.csv。均用 python3，程序名换为各自路径。
- 按 V6.27 设置 SUITE、PACK、V、BIN、C，bash run.sh 后运行 python3 analyze.py。两核各七轮五端 36 项共 2520 条计时全部校验。综合分按组等权，不计四项压力负载，区间为分层重采样。
- repeat.py cases.lua C V6 reuse 每场景按 V6 校准约 15 ms，每核十轮。repeat.txt 依次为场景、重复数、两核各自及合并的配对中位数和候选较快的轮数。fields.py C V6 select reuse 为 15 轮预生成短串动态键，预分配哈希容量 65536，每次 50000 项，输出 ns 中位数。单布局，不同进程哈希种子未固定。
