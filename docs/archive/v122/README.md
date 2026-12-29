# V12 跨机制实验复核

基线 ac707d4，Linux x86-64、Rust 1.100.1、锁定依赖、普通 Full Release、无 PGO/JIT。base 和原 T 使用 v121 的同布局归档程序，仅使用本轮计时。T 是 type 一参一返回免帧，A 和 M 分别在 ADD、MULK 对两个浮点数提前求值。ta、tm、tam 是三种独立组合。布局均为默认和固定链接重排 17、83，未按结果选布局。完整组合补丁分别直接对基线应用，与单项补丁二选一。sha256 摘要见 SHA256SUMS，meta.json 仅用于校准次数、负载及依赖识别。

combo.py 使用 36 项原始用例，补充独立的浮点 fp 及混合输入 mix。CPU 2、3 上逐布局两批，每批每用例 6 轮，每轮 6 角色（base、repeat 同一主线文件、T、TA、TM、TAM）。轮内串行独立进程，Williams 平衡顺序。以外部子进程 CPU 时钟计时，排除启动、加载、预热、初始 GC，包含结尾输出同步。按轮以两份基线几何均值为分母，逐用例取对数比中位数，各用例和三个布局按几何平均等权汇总。负数表示耗时降低。other22 为核心去掉 ast 和 motion。组合对 T 直接配对，不能用摘要列相除替代。两逻辑 CPU 均在同一机器，重复差异用于估计波动，不代表置信区间。

在本目录运行 bash run.sh 与 python3 robustness.py 可复算主表，原始文件包含 CPU 和墙钟时间。复测需在新目录备齐 bin/C、bin/base、bin/t 及对应重排版、外部库和 Rust 工具链，设置 D 指向测试目录、A 指向含 pack 的库目录，按实际路径调整 build.sh 中的工作树根，运行 bash build.sh、bash gate.sh、python3 -B combo.py 和 python3 -B verify.py。未打包第三方库和二进制。不要同时启动多个测量脚本，它们共用 sample.lua。

默认布局加长复测依次运行 python3 -B focus.py 和 python3 -B confirm.py。前者还需 bin/a、bin/m、bin/am，四批各八轮，后者主线和 TM 各两份，四批各四轮。两者都使用校准次数的 1.35 倍。已有原始数据可直接运行 python3 stats.py focus confirm 复算。summary 表以 median 为主，mean 为敏感性对照。
