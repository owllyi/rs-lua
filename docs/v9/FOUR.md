# V9.1a 同底材四组回放

结论：暂不为数组主动扩栈。保留指针作为基线。单步 Handler 在乱序中有价值，原序未稳定胜出。没有验证连续尾跳。

## 对照

c07ab7a，Linux x86-64 Xeon Platinum 8573C，Rust 1.100.1，无 JIT、PGO。由临时 full VM 在普通分派点记录 behavior、closure、combat、join、motion 各前 65536 字，含预热。原 StackValue、Instruction 和操作体共用，所有槽用整数初始化，关闭距离逐槽校验。按原始寄存器编号执行 MOVE、LOADI、LOADK、ADD、ADDI、MULK、MODK、LT 和整数 FORLOOP 的数据操作。常量池统一为正整数，分支只统计结果，后继按记录顺序。无真实帧、轮询、表访问或错误处理。f 仅保留这些操作，fs 对它们等频打乱，all 保留原顺序，其他操作只返回交接标记。不能把这些数与完整 VM 或 C Lua 的指令数相除。

A 指针集中，B 数组集中，C 指针 Handler，D 数组 Handler。K=1，C 直接传基址，避免指针的指针。四组均核对条数、事件和最终槽值摘要。Cachegrind 3.24 的模拟 Ir 用 12 遍减 2 遍再除以增量操作数。每计时构建按 CPU 1、2 各九轮随机顺序，案例取中位数后几何平均，共 4320 条计时。单位为每个回放操作。

|测量|A|B|C|D|B/A|D/C|C/A|D/B|D/A|交互|
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
|f Ir|32.976|32.976|29.328|29.328|1|1|0.889|0.889|0.889|1|
|f 墙钟 ns|2.685|2.471|2.668|2.606|0.920|0.977|0.994|1.055|0.971|1.061|
|f 64B 对齐墙钟 ns|2.308|2.269|2.357|2.345|0.983|0.995|1.021|1.033|1.016|1.012|
|f CPU ns|2.231|2.181|2.312|2.634|0.978|1.139|1.037|1.208|1.181|1.165|
|f 合并相同代码 CPU ns|2.325|2.200|2.280|2.292|0.946|1.005|0.980|1.042|0.986|1.063|
|fs CPU ns|10.717|10.795|9.783|10.554|1.007|1.079|0.913|0.978|0.985|1.071|
|all CPU ns|1.734|1.585|2.088|2.398|0.914|1.148|1.204|1.513|1.383|1.257|

交互为 DA/(BC)。A、B 循环各 807 字节，C、D 驱动各 838 字节，另有 128 项函数表和处理器。objdump 去掉地址和重定位后同类驱动指令序列一致，链接器 ICF 将两套对应处理器合并到相同地址。集中版通过间接跳转，Handler 每次间接 call 后返回。Ir 节省与分派组织有关，两种寻址未见指令差。墙钟有调度噪声，CPU 时间是另一构建。未取得硬件分支计数，不能断定预测失败是原因。

## 收益门槛

上轮选择性扩栈相对普通 full 耗时比 1.3735/1.3180，需省下候选总时间的 4.04%。若假定可用容量占比 62.42% 也等于可优化耗时占比，局部需降约 6.47%。若只算同构建开关成本 +0.42%，则约需 0.67%。这两项均是敏感性分析，分派数不能直接代表耗时，开关也影响布局。B 在 f 的四个构建均较快，但没有寻址指令差，优势随布局变化，无法可靠外推。D 没有胜过 B。千深协程峰值 11.00 → 22.77 MiB 是单独约束。现有证据不足以接受该代价。后续若探索 Handler，保留原栈与指针，先验证有界链能否实际生成尾跳及其宿主栈上界。

## 复现

从仓库根运行。O 为干净临时副本，T 为独立空目录，均为绝对路径。配置好 valgrind 及 Rust PATH。

```sh
python3 tools/v9/trace.py "$O"
(cd "$O" && cargo build --offline --release --features full --bin lua)
for k in behavior closure combat join motion; do
  (echo "local case,reps='$k',64"; cat benchmarks/lua-suite/cases.lua) | TRACE="$T/$k" "$O/target/release/lua" -E -
done
R="$PWD"
rustc --edition=2024 -Copt-level=3 -Cpanic=abort -Ccodegen-units=1 -Cstrip=debuginfo tools/v9/four.rs -o "$T/four"
cd "$T"
python3 "$R/tools/v9/measure.py" ir >ir.csv
python3 "$R/tools/v9/measure.py" ns >ns.csv
python3 "$R/tools/v9/summary.py" ir.csv ns.csv
```

其余三组分别追加 -Cllvm-args=--align-all-functions=6、--cfg cpu、--cfg cpu -Clink-arg=-Wl,--icf=all 后单独计时，保留独立输出。
