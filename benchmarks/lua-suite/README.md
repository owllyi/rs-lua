# Lua 5.5 综合负载集 1.0 候选版

复制整个目录即可使用。只需 Python 3.10+ 标准库和两个以上可执行的 Lua 5.5 命令行解释器。无需 Git、Cargo、网络、编译器或特定项目目录。使用同平台、同架构的可信程序。计时要求 os.clock 可用。脚本接受的路径可以含空格。

## 快速运行

在本目录下执行。把路径换成本机程序位置，输出目录必须尚不存在。第一个标签是基准，建议使用官方 Lua 5.5.1。

```sh
python3 run.py trial C=/opt/lua/bin/lua candidate=/opt/test/lua
python3 report.py trial > trial/summary.csv
```

可加 repeat=/opt/test/lua 作为同程序噪声对照。默认两批各 10 轮，自动调度。Linux 可加 --cpus 2,3 固定批次核心，须在进程允许的集合内。长测可加 --rounds 30 --ms 50。跨平台复测须记录系统、编译参数和 CPU 型号，分别汇报。不要同时运行编译或其他基准。

可选 --balanced 在每个用例、每个 CPU 批次内平衡运行位置和相邻程序的先后顺序。N 个程序角色（含重复对照）需要完整区组，偶数 N 用 N 的倍数轮，奇数 N 用 2N 的倍数轮。例如四个角色可以用 --balanced --rounds 12 --seed 6501。--seed 控制套件顺序，不固定解释器内部哈希种子。默认保持随机排列。time.csv 的行序记录实际执行顺序，meta.json 保存种子与是否平衡。平衡顺序不能消除系统噪声，仍应核对相同程序间的偏差。

## 场景

|分类|两个独立工作单元|
|---|---|
|game|战斗帧更新、空间分桶邻居检查|
|ai|网格广度优先寻路、行为状态机|
|network|二进制报文打包解包、请求解析与路由分派|
|data|订单过滤分组排序、SKU 价格关联|
|numeric|矩阵乘法、浮点运动积分|
|serialization|定长记录编码解码、简化 CSV 写入读取|
|text|日志筛选、模板占位符替换|
|config|默认值继承、简化配置解析|
|objects|元表方法、闭包状态计算|
|async_jobs|协程轮转、事件发布订阅|
|memory|短命嵌套对象、对象池复用|
|language|递归表达式求值、动态编译与执行|

可选参数 --pack DIR 增加第三方库组。目录应各有唯一一个匹配项，详见 run.py 的 LIBS，依次是 dkjson/*/dkjson.lua、base64/*/base64.lua、fifo/*/fifo.lua、lua-toml/*/toml.lua。只加载本机可信文件，不自动安装。四个场景分别测试 JSON 往返、二进制文本编码、队列和 TOML 解析。缺少依赖时去掉参数，核心成绩仍可独立比较。

## 如何读结果

- 每次启动独立进程，预热一次后完整收集，再计时。首个程序用八次操作估计批量大小，默认目标 12 ms，所有角色和批次复用相同次数。输入随迭代改变。随机顺序固定种子。只计脚本 CPU 时间，排除启动、第三方模块加载和诊断。
- meta.json 记录程序、场景与可选依赖摘要。time.csv 保留批次、轮次、角色、操作次数、预热结果、校验和及毫秒数。输出不符、超时或数据不完整应停止解读，先查明原因。校验和不能证明所有内部状态一致。
- report.py 先算每个用例同轮耗时比的中位数，再按组内、组间两级等权几何平均。core 仅含 12 组，extended 增加一个库组，越小越快。all 汇总所有配对。可用 --reference 标签检查重复程序的噪声。观察每个子项，尤其是两批方向不同或重复程序偏离 1.00 的项。
- 这是可重放的合成负载。没有真实网络、磁盘、并发服务、长时内存压力或生产流量权重。不得单凭总分判断兼容性或上线。不要按脚本名称、迭代常数或输出特判。

## 扩展覆盖与复测

- --stress 添加四项独立压力场景。small 为 128 笔订单和 13 个键，hot 为 8192 笔订单和至多 5 个键（包含单键），wide 为 8192 笔订单和 2039 个键，skew 将约 90% 的写入集中到三个键。stress 只输出组与单项成绩，不进入 core 或 extended。
- --extra 配合 --pack 使用。在原四个库基础上增加 classic/*/classic.lua、queue/*/queue.lua、semver/*/semver.lua 和 middleclass/*/middleclass.lua。使用八库时库组仍只占扩展总分的 1/13。不同依赖集合的 extended 不可直接比较。
- python3 -B test_report.py 检查权重和对缺项、重复、校验不一致及非法计时的拒绝。无需安装第三方库。
- Windows 在本目录用以下 PowerShell 命令复测。使用相同提交的 release 程序，默认不绑核。保留 CPU 型号、系统版本、编译参数和整个 win-trial 目录。不要与 Linux 成绩混算。

```powershell
py -3 -B test_report.py
py -3 run.py win-trial C=C:\lua551\lua.exe main=C:\main\lua.exe candidate=C:\candidate\lua.exe repeat=C:\main\lua.exe --rounds 20 --ms 50 --stress
py -3 report.py win-trial | Set-Content -Encoding utf8 win-trial/summary.csv
py -3 report.py win-trial --reference main | Set-Content -Encoding utf8 win-trial/control.csv
```

## 回退判定建议

首先检查所有程序的摘要、相同工作量和输出，确认两个重复角色的二进制摘要一致。至少两个独立批次各 10 轮。建议使用下列人工复核规则，尚不自动阻止合并。

1. 同程序直接配对时，任一批 core 偏离 1 超过 3% 就将本次综合结论标记为未决。单项偏离超过 10% 时单独复测。增加到每项 50 ms 以上、每批 20 轮，排除系统负载后再判断。
2. 默认以官方 C 的同轮时间为分母。回退检查另用 --reference 指定旧版本。若候选相对旧版两批 core 均慢超过 5%，或同一单项两批均慢超过 10%，且超过该批重复对照的偏差，列为待确认回退。需独立重跑确认，不能只看总分。
3. 任何结果不一致均优先排查正确性。不同工作量、库集合、操作系统和构建配置分开报告。新增优化必须展示有代表性的命中场景与未命中成本。
