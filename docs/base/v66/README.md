# V6.6 调用与表写入成本拆分

研究基线 b42d675，main 5a6f6dc 与 f10ea56 运行时相同。Linux Xeon Platinum 8573C，普通 release full CLI，Rust 1.100.1，隔离副本仅生成 rlib。实验源码只由 variant.py 写入一次性副本。未修改生产 VM。

## 1. 先分离调用与捕获

probe.lua 对同一整数费率计算五种实现。相同结果、40 万次迭代。时间按同核同轮官方 C Lua 5.5.1 为 1，CPU 2、3 各十轮，随机顺序。另用 Valgrind 3.24 Callgrind 统计 Ir，以 25000 和 5000 次的差除以 40000（预热和计时各执行一次）。这是估计的每迭代动态指令数，含循环和算术，不等于硬件退休计数，不能推断缓存或预测失误。

|操作|main/C 耗时|V6/C 耗时|C 指令|main 指令|V6 指令|
|---|---:|---:|---:|---:|---:|
|直接计算|1.072|1.287|235|170|336|
|普通三参函数|2.318|1.343|460|1268|668|
|只读捕获费率|2.184|1.192|460|1250|668|
|更新已关闭捕获|2.266|1.417|486|1334|732|
|更新开放捕获|2.236|1.323|486|1379|732|

main 普通调用已出现 808 条超额指令，关闭捕获时为 848 条。V6 对应 208 与 246 条。参数数量、MOVE 和局部变量也有变化，差值不能当作 UpValue 单价。支持优先检查共同的参数传递、建帧、返回和分派，缺少把开销全部归给闭包的证据。下一步固定参数和结果个数，用同一调用体分别改变深度与捕获读写次数。

## 2. 同算术下增加一次写入

先填充五个键，键范围为 1..5、0..4、-5..-1，后两组引入哈希访问。arith 与 store 使用同一取模、累加与索引，store 多一次写入。用每次 store 的 Ir 减 arith，得到按整条循环估算的写入增量。

|键范围|C|V6|试验版|
|---|---:|---:|---:|
|1..5|54|228|162|
|0..4|约 61|242|176|
|-5..-1|约 86|302|234|

V6 的 src/core/lvm/runtime/execute.rs 第 341 行对表写入统一使用 protect!，第 191–199 行保存 PC、更新 top、退役并恢复窗口。src/core/ltm.rs 第 211–225 行随后才尝试写入。C Lua lvm.c 第 1368–1385 行先做快速写，失败才保护慢路径。V6 的 ltable.rs 第 576–578 行明确现有探测不能分配或回调，write_array 和 write_node 自行执行写屏障。

实验复用 luaH_pset，只在第一次未命中时进入保护，后续 __newindex 委托仍逐跳检查。保留 GC 屏障、错误、挂起和链上限。正整数写入的额外差距约从 174 条缩至 108 条，缩小约 38%。这包括内联和布局影响。C 的整数专门寻址与 V6 通用 write_slot、屏障和分派仍需分别计量。只读与普通函数指令也有变化，不能把全部收益归于现场保存。

## 3. 验证与复现

probe.lua 共 1600 条计时，另有 160 个独立计数进程。基线计时期间计数任务绑定另一逻辑 CPU，可能共享硬件。定向十项共 800 条，试验版相对 V6 两批几何均值 0.974、0.948，同程序对照 0.993、0.990。定向用例有选择偏差。两套业务均使用 main 的 benchmarks/lua-suite，focus 的 core 只表示十项子集。完整套件的 stress 不进总分。

edge.lua、table_borders、table_reserve、table_writes、vm_tables、dispatch_edges 输出与 C 一致。gc_short_tables 分别指定 incremental、generational 与 empty、array、record 六组参数，双方断言均通过。未跑完整官方、三接口、Windows、PGO 和长期压力验证。

在本目录使用指向独立程序的绝对路径，正式执行前另存原始结果。生成候选时在一次性 V6 副本执行 python3 variant.py COPY，再对 COPY/src/core/ltm.rs 使用 rustfmt --edition 2024，按同一构建参数生成 TRIAL。S 指向 main 套件，PACK 为可信的八库目录。

```sh
python3 run.py C MAIN V6 >time.csv
python3 count.py C MAIN V6 >ir.csv
sed 's/("C","main","V6")/("trial",)/' count.py | python3 - TRIAL >trial-ir.csv
python3 report.py >summary.csv
python3 focus.py "$S" focus-new --cpus 2,3 --ms 18 --rounds 10 C=C V6=V6 trial=TRIAL repeat=V6
python3 "$S/run.py" full-new --cpus 2,3 --ms 14 --rounds 10 --extra --stress --pack PACK C=C V6=V6 trial=TRIAL repeat=V6
python3 "$S/report.py" full-new
python3 "$S/report.py" full-new --reference V6
```

## 4. 全量判断

完整 36 项 2880 条输出匹配，按核心 24 项加八库计算扩展总分，四项压力单列。V6/C 为 1.3708，实验/C 为 1.3600。直接按同轮实验/V6 取中位再汇总，两批为 1.00684 和 0.99812，合并 1.00189，同程序对照 0.99968。中位比不可相除，前两项的商不能作为改进幅度。matrix 两批慢 16.4%、14.0%，parseini 和 events 也均慢超过 5%。未证明跨负载整体收益，保留研究脚本，不采用候选。定向和全量计时都可能与另一核心的指令采样短暂重叠。

下一轮优先检验 C ltable.h 第 57 行直接访问数组标签与 V6 ltable.rs 第 766 行通用槽位查找之差。固定调用边界，对已有整数槽分别核对标签读取、值写入、屏障与机器栈流量。以 matrix 为无关路径对照，复核跨布局回退。先验证指令来源再决定是否扩大实现。
