# 第 8 步 · omniLua 机制拆解

环境为 Linux x86-64、AMD EPYC 9V74、Rust 1.100.1。独立测试目录，未修改 rs-lua。原版 bin/omni 为 ianm199/omnilua d3903c3a35cce7550c7f380207eac0f905b9e324 CLI，C 为官方 5.5.1，rs 为 ac707d4 Full Release。无 PGO/JIT。各自正常发布配置。meta.json 来自上次四方对照，仅沿用负载、依赖和校准次数，当前二进制见 SHA256SUMS。运行脚本会写 sample.lua，必须串行，各次独立进程，OMNILUA_VERSION=5.5。bench.py 外部 Linux 子进程 CPU 时钟，预热及强制 GC 后开始，计时含末尾校验输出同步，另存墙钟。每轮重排用例，批内每项使用随机 Williams 顺序，校验 warm 和 checksum，无耗时剔除。原有 cases.lua 未改。

## 复核

在新目录放入原版 bin/C、bin/rs、bin/omni 和代码，A 环境变量指向含 pack 的目录，外部 Lua 库匹配 meta.json。独立检出上面指定的 omniLua 到 src。在 src 运行 python3 ../edit.py 后 cargo +1.100.1 build --release --locked -p omnilua-cli，复制 target/release/omnilua 到 ../bin/sw。再 python3 ../profile.py 同样构建到 ../bin/profile。包内不含第三方源码或二进制。回到上层，移开已存在的结果文件后依次 python3 -B test.py、focus.py、cross.py、count.py。复算已有数据只需 python3 stats.py main focus 和 python3 ci.py。

- main.csv 36×2批×8轮×8角色，CPU 2、3。on 和 repeat 为同一份 sw 默认行为。noQ 在构建执行副本后恢复 86–110 特化及融合指令头并禁止动态浮点特化，保留验证、扫描、执行副本和其他快路径。noI 取消内建 ipairs 辅助函数身份缓存，保留常规迭代器。both 同时关闭两组。sw 与原版机器码布局可不同，消融以 sw 自身为对照。compile 仍包括额外掩码扫描成本。
- focus.csv 4项×4批×8轮×8角色，CPU 3、2、2、3，双倍循环。field、loop、table 分别屏蔽 108 字段整数增量、86 数值循环、110 字段接表操作。other 关闭余下 Q 和动态浮点特化。pair 关闭 108 和 ipairs 快路径。按生成后的指令头屏蔽，未重新匹配其他融合。
- cross.csv 原版三个解释器，combat 三倍循环，2批各12轮。orig 原样，num 改为连续数组 1..128 数值遍历，reg 把两个立即数改为局部寄存器变量，both 同时改写。改写只针对这个输入等价，改变字节码和寄存器占用，无法单独归因。
- counts.csv 单独插桩，7 次工作量减 0 次，消去装载预热，含驱动循环。0–127 为 VM 派发次数，Q 为其中 86–127，ip_hits 包含终止检查，field_hits 只计成功原地整数更新。与 CPU 硬件指令无对应关系。
- maincpu_ms.csv 等为无量纲配对耗时比，逐项取同轮对数比中位数，各项等权几何平均。intervals.csv 在各用例各批内独立重采样配对轮次 3000 次，95% 百分位区间，未校正多重比较，未涵盖机器差异和系统性偏差。直接比值不能用汇总列相除还原。
- confirm.py 为发现专项重复角色偏移后追加的 combat 复核。四倍循环，12批每批4轮，两个开启和两个关闭 108 的角色。confirm_stats.py 输出 confirm.txt，三行依次为两组几何均值比、关闭组内部重复比、开启组内部重复比。每行是配对中位比、95% 下上限、前后半段。verify.py 校验四个测试的顺序和输出，detail.py 生成 hits.csv。
