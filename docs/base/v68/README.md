# V6.8 递归与标准库调用成本

基于 59a432e，无运行时修改。Linux x86-64 普通 release，未使用 PGO。四个二进制按 [哈希清单](../v67-integration/hashes.txt) 排列。old 是原 V6，inline 是上轮实验，full 是合入后的常规构建。下文只讨论本组程序。

## 复测

每轮随机交错，固定 CPU 2，20 轮，每次运行 900 棵树或等量循环。计入建树，校验总和。耗时用 os.clock，表中比值为同轮配对中位数。动态指令取 Callgrind 10 次与 2 次之差，除以 8184。单位为一次节点访问或一次循环，含外层摊销。

|用例|C 指令|full 指令|full/C 耗时|
|---|---:|---:|---:|
|原 AST|604|1142|1.87|
|局部 type|568|1087|1.93|
|深度判叶|285|488|1.58|
|深度判叶且去掉子节点读取|270|456|1.55|
|循环调用 type|333|717|2.26|
|循环调用 math.abs|271|564|1.91|
|循环调用 Lua 恒等函数|233|351|1.45|

原 AST 的 full/old 配对中位数 0.994，指令从 1164 降至 1142。未复现上轮 5.57% 的耗时回退，不能认定其消失。树访问只解释深度版与无表版之间约 17 条额外指令。深度版增加了参数和减法，不能直接用它与原 AST 的差值归因给 type。

## 调用链

Lua 5.5.1 ldo.c:644 的 precallC 直接调用函数。full 从 src/core/lvm/runtime/execute.rs:492 经 src/core/ldo.rs:318、src/core/lresume.rs:124、src/ffi/bridge.rs:12 到 src/c_api/shim/protect.c:71。该路径为允许重入和异常的外部回调设置保护，内建标准库函数也走这里。

self.txt 是独立长循环的 Callgrind 函数自身成本，含启动摊销。以 abs 为例，full 的 resolve_other 和 poscall 约 179 条，C 的 precall 和 poscall 约 89 条。保护入口与 setjmp 系列合计约 64 条。另有 VM 函数自身 231 对 122 条，受内联和职责边界影响，不能全算成分派。type 还经 src/libs/lbaselib.rs:806 和 :70 生成字符串，不能把 new_string 的全部开销算成净差。即使完全消除 64 条保护成本，也只能解释原 AST 约 538 条差距的 12%。指令比例不能直接换算耗时。

## 固定递归的交叉验证

同样的树和深度判叶，每个节点增加一次丢弃返回值的调用。扣除各自的深度版基线。

|附加操作|C 增量|full 增量|增量差|完整用例耗时 full/C|
|---|---:|---:|---:|---:|
|无|0|0|0|1.69|
|局部 Lua 恒等函数|172|267|95|1.72|
|局部 type|276|623|347|2.14|
|全局 type|309|714|405|1.98|

局部 type 的额外差距约占该变体总指令差的 63%。全局查找会扩大指令差，但耗时排序没有同步变化。这个实验包括调用准备、实际函数体、返回和外围字节码变化，不能直接外推到原 AST 或综合负载。abs 也慢，下一步先研究共用的内建调用路径。

优先验证一个独立构建，仅对能证明不跨 Rust 栈跳转的内建实现采用 Rust 状态返回。保留外部 C 回调保护与导出函数身份。对照相同输入和返回值数量，检查正常返回、错误、hook、栈扩容和重入，再决定能否推广。另行比较帧准备与结果搬移的成本。若收益局限于 type，或影响 C 兼容，放弃该方案。纯 Lua 递归仍有约 203 条差距，需要独立处理。

## 复现

在本目录执行，先设置四个程序的绝对路径。需要 Valgrind 和 callgrind_annotate。以下命令会覆盖本目录对应数据。

```sh
taskset -c 2 python3 run.py "$C" "$OLD" "$INLINE" "$FULL"
taskset -c 2 python3 run.py "$C" "$OLD" "$INLINE" "$FULL" --matched
taskset -c 3 python3 profile.py "$C" "$FULL" > self.txt
python3 summary.py time.csv
python3 summary.py matched-time.csv
```

汇总列为用例、四程序纳秒中位数、full/C、full/old 配对中位数。部分初测与另一核运行的分析工具重叠。时间结果用于定位，未作跨机结论。
