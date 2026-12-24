## 复现 V6.27

在独立副本应用 boundary.patch，构建 boundary。继续应用 ../v624/one.patch，构建 both。两次均使用 cargo build --release --offline --locked --features full --bin lua。C、V6、one、boundary、both 在命令中均换成对应可执行文件路径。

- 导出 T 为官方 5.5.1 测试目录。bash check.sh boundary both。两版均通过官方 nextvar.lua、sort.lua 和 V6.19–24 表专项（含 audit.lua 输出比对）。未做 Windows、其他接口模式或全套官方测试。
- python3 verify.py . V6 one boundary both 生成 verify.csv。python3 trace.py luac C V6 one boundary both 使用官方字节码，Callgrind 地址差分，取每轮展开九次和一次的差值，方法同 V6.11。输出 instructions.txt 和 trace.csv。
- taskset -c 2 python3 measure.py C V6 one boundary both 产生 ir.txt 和 time.csv。python3 summary.py 输出五端 ns 中位数及 boundary/V6、both/boundary、both/V6 的配对比。
- 设置 SUITE、PACK、C、V、BIN 指向独立 Lua 套件、库包、官方 C、V6、另外三个程序所在目录。bash run.sh 后运行 python3 analyze.py。脚本先逐负载求配对中位数，再对组内和组间等权取几何均值。按 CPU 分层成轮重采样 2000 次，区间只描述当前布局。36 项含 24 核心、8 库及 4 项单列压力测试，extended 不含压力项。每个程序只有一个布局。
- negative.py 与 trace.py 使用相同参数，另测负一键，输出 neg.txt 和 neg.csv。
