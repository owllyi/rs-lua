# V10.5 迭代器与布局隔离实验

主线 V10.2 8b2cea22d73e54aa42ea924f474fa91ffd15e614。Rust 1.100.1 Full Release，锁定依赖，未启用 PGO/JIT。IA 只含 ipairs 数组命中快路径 A，以及让 ipairsaux 和 next 跳过 evaluate 分派的 I。没有字符串改动。

## 控制变量

1. base 与 ia 直接复用上轮程序。独立重建的 base-std、ia-std 分别与前述两份程序逐字节相同。
2. 每次链接由 pair-cc 把同一批目标文件交给 LLD 两次。move 只添加符号排序文件，优先放置 luaV_execute。函数大小均为 0x68cf 字节。base 地址从 0xbe9f0 变为 0x41d70，IA 从 0xbec40 变为 0x41e00。这会同时改变其他函数和相对跳转距离，不能单独归因于某个地址或 CPU 部件。
3. switch-std 与 switch-move 各自使用同一个可执行文件，以环境变量 RS_ITER 在库初始化时选择 off、a、i、ia。repeat 与 off 完全相同。同一文件内比较消除了编译差异，代价是多出开关读取和分支，只作诊断。未经请求未加入生产代码。
4. 两个 CPU 串行，按轮随机打乱角色顺序，计时来自 Lua os.clock。focus 为 CPU 2、3 各 12 轮，9 项负载，每轮每项 14 个角色。confirm 为 CPU 3、2 各 24 轮，复核 motion 和 iter。分别按 C Lua 5.5.1 的 14、22 ms 校准工作量。全部校验预热值和结果。iter 为 ipairs 遍历 128 元素数组，nums 为数字下标遍历，其余来自标准套件。每轮耗时比取中位数，按 CPU 分层重采样 2000 次估算 95% 区间。未校正多重比较，单机结果不外推。

## 结论

A 在相同程序内提升 ipairs 的证据充分。I 无明确额外价值。独立 IA 的 motion 回退在两批都出现，同一文件开关并未复现该量级的损失。仅改变链接排序就让 IA 的 motion 分别慢 12.26%、9.47%，说明布局敏感性确实存在。不能据此把原回退全归因于布局。重排没有解决交付版问题。不合入 IA 或该链接策略。

confirm 加长复核的耗时变化如下，括号内为 95% 区间。

|比较|motion|ipairs|
|---|---:|---:|
|原版 IA 对 V10.2|+18.76%（+6.94 至 +24.74）|−15.17%|
|重排 IA 对重排 V10.2|+25.79%（+17.22 至 +34.56）|−19.34%|
|同文件开 A|−2.21%（−6.99 至 +2.15）|−19.24%|
|同文件开 I|−0.67%（−12.56 至 +7.64）|−5.21%，区间跨零|
|同文件开 IA|−2.88%（−12.61 至 +4.68）|−19.06%|
|重排同文件开 A|−3.72%（−10.75 至 +3.43）|−21.50%|
|重排同文件开 IA|+0.50%（−10.09 至 +9.80）|−16.28%|

首批原版 IA 对基线 motion +22.46%，重排 +42.07%。同文件切换 IA 则为 +2.55% 和 −9.82%，区间跨零。首批 combat 同文件切换 IA 两布局分别 −4.96%、−7.40%，区间跨零。未重新测量完整综合套件。不同角色的配对中位数不可相除反推其他对比。

非计时调用跟踪 seed 17，四程序一致。motion 对 ipairsaux、next 均零调用，仅调用一次 math.floor。combat 和 path 对 ipairsaux 分别调用 4128、4815 次。hot 调用 next 6 次。两布局开关四状态均通过 11 个差分脚本。未重跑全仓测试。

## 复现

证据包不含第三方依赖和二进制。使用新目录 D，创建 bin、logs、data。R 为基线源码，S 为其 benchmarks/lua-suite，C 为官方 Lua，A 为含 fixtures 的审计目录。将 pair-cc 标为可执行，运行 bash build.sh，复制 bin/base-std、bin/ia-std 为 bin/base、bin/ia。运行 bash go.sh，再运行 LABEL=confirm N=24 python3 -B confirm.py 22 motion iter，python3 compare.py confirm 以及 python3 -B trace.py。链接器排序文件依赖当前工具链生成的符号名，检查 data/addresses。初次链接参数接口错误已修复，计时使用核对过的产物。switch.patch 只用于单进程单配置诊断。
