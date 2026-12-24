## 复核说明

- 在干净基线副本应用 split.patch。沿用 V6.25 构建方法，LAYOUT_BUILD=split，LAYOUT_PADS=16,32,48,64。BIN 中的 base 文件来自 V6.16。old 为 V6.24 原始候选。用 python3 ../v616/verify.py BIN base split 生成 verify.csv。
- 两版 VM 体积为 26831 与 27526 字节。每版内部归一化 VM 指纹分别一致。按入口地址模 64 依次为 0、16、32、48 配对。两版绝对入口地址和基本块位置有差异，不能据此证明硬件层面的因果。
- 原始 split-0 通过官方 nextvar.lua、sort.lua、V6.19 至 V6.24 的表专项与 V6.21 输出核对。未测 Windows、其他接口模式或 PGO。
- python3 measure.py C V6 old split-0 输出 ir.txt，summary.py 分析 time.csv。python3 count.py cases.lua V6 split-0 输出 count.csv。python3 trace.py luac C V6 old split-0 输出 instructions.txt。各程序名换为对应绝对路径。
- python3 pool.py cases.lua C V6 split-0 BIN，python3 stats.py 输出 stats.txt。O 为 split-0，D 为 old，V 为 V6。split 场景指字段分桶，chain 为碰撞。两核每核 15 轮，独立进程，重采样方法见 V6.25。
- 按 V6.25 设置环境变量后 bash run.sh，python3 ../v625/analyze.py。o 为本次 split 候选。两核各 5 轮，四对布局和一个 C，36 项。extended 按组等权，压力项单报。时间区间是固定构建下分层重采样的探索性 95% 区间。
- forced 使用 cargo build --offline --release --features full --bin lua，重复同组功能检查通过。python3 force.py cases.lua C V6 forced split-0，python3 force_stats.py 输出 force.txt（O 为 forced，D 为 split-0）。在 forced 子目录运行 python3 check.py luac forced。
