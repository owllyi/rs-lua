# V6.12 表写入独立实验与栈访问归因

基线 25a7f61，Linux x86-64 普通 release full，无 PGO。研究副本，不修改产品。before 是未改动的 V6，write 只应用 V6.11 write.patch，jump 为 V6.10 integer.patch 加 V6.11 jump.patch，both 为 jump 再加 write.patch。repeat 和 before 是同一程序。补丁不改变外部 API。

## 机器码证据

沿用 [V6.11](../v611/README.md) 的官方字节码、Callgrind 差分和 GNU objdump。每格为动态指令数 / 显式 rsp 栈寻址指令数。排除 lea，不包含隐式压栈和通过其他寄存器间接访问栈的指令。栈寻址不能直接换算成溢出或 CPU 周期。

|操作|C|before|write|jump|both|
|---|---:|---:|---:|---:|---:|
|SETFIELD|73/7|210/32|125/29|208/34|129/32|
|SETI|47/1|140/23|96/15|138/25|101/19|
|GETFIELD|59/5|94/11|90/11|94/13|91/13|
|MOVE|21/0|29/0|28/2|29/2|28/2|

短字符串命中时，before 有 22 次解释器栈寻址和 10 次 write_slot 栈寻址。write 中这三个调用消失，29 次全在解释器内部。both 同一路径无调用却有 32 次。不能把这 32 次解释为调用约定的必需开销。

以 write 为例，按 stack.csv 的偏移对照反汇编。0x10 与 0x18 暂存写入值的载荷和类型，最后加载到 rsi 和 edx 再存到目标节点。0x08 暂存并恢复 PC。键从 0xf0 读回后写至 0x120，后续又经过 0xa0 和 0xc0。两条 lea 取 0xf9、0x129 的地址，随后用两个重叠的四字节传送复制 7 字节。这四次间接访存未算入 29 次。对应 src/defs/lobject.rs:17–22 的 repr(C) 结构，8 字节载荷、1 字节标签及尾部对齐空间。只能从最终机器码识别数据移动，无法把所有临时槽精确归因给寄存器分配器。

## 复现

各版本用隔离目录 cargo build --release --features full --bin lua。FIELDS 在 write 上应用本目录 fields.patch。SUITE 指向 main 5a6f6dc 的 benchmarks/lua-suite，PACK 为 full/meta.json 对应的测试库。以下命令在本目录执行，会覆盖数据。生成的 asm 是地址排序的差分集合，不表示运行时顺序。

```bash
python3 inspect_ops.py "$LUAC" "$C" "$BEFORE" "$WRITE" "$JUMP" "$BOTH"
python3 inspect_ops.py "$LUAC" "$FIELDS"
python3 stack.py . > stack.csv
taskset -c 2 python3 micro.py "$C" "$BEFORE" "$WRITE" "$FIELDS"
python3 "$SUITE/run.py" replay --cpus 2,3 --rounds 10 --ms 12 --pack "$PACK" --extra --stress C="$C" before="$BEFORE" write="$WRITE" jump="$JUMP" both="$BOTH" repeat="$BEFORE"
for ref in C before write jump; do
  python3 "$SUITE/report.py" replay --reference "$ref" > "replay-$ref.csv"
done
python3 paired.py
```

paired.py 默认读取已保存的 full，复跑时将其输入目录改为 replay。配对比值先按场景取中位数，再对组内、组间做几何平均，扩展分不含压力组。在每个 CPU 批次内按轮配对重采样 2000 次，保留全部负载。最后两列为 95% 区间。交互比值为 (both/jump)/(write/before)，小于 1 表示与跳转补丁组合时写入优化相对更有利。区间只反映本机本次计时波动。

## 综合对照与决策

普通构建 36 项 × 6 角色 × 10 轮 × 2 批，共 4320 条，校验相同。write 与官方 C 对照 vm_compare、vm_control、vm_control_matrix、vm_fetch、vm_iteration、vm_tables、table_writes、table_borders、table_reserve、dispatch_edges 通过。未运行三接口完整回归、Windows 或 PGO。

|构建|对 C|对 before|
|---|---:|---:|
|before|1.3296|1|
|write|1.3566|1.0303|
|jump|1.3500|1.0076|
|both|1.3269|0.9952|
|重复 before|1.3426|1.0053|

独立写入补丁对 before 的两批比值为 1.0283 和 1.0362，合并区间 1.0163–1.0434。换重复基线为分母仍为 1.0186（1.0063–1.0318）。在 jump 上增加它却是 0.9811（0.9710–0.9909）。交互比值 0.9569（0.9402–0.9725）。有明确的构建间交互，不能按独立收益相加。合并版相对原版的差距与重复基线波动同量级。两个补丁都不建议进入正式版本。

## 验证填充区和非写入路径

fields.patch 在规范化之后重新用两个字段构造键，保持结构布局。SETFIELD 热地址和汇编与 write 完全相同，仍为 125 条和 29 次显式栈访问。说明这种源码写法没有改变编译器产物，不能用它测出消除填充区的净收益。

另做 24 轮随机交错计时，固定 CPU 2，四种程序、六项输入、576 条。micro_report.py 输出顺序为 before/C、write/C、fields/C、write/before、fields/before、fields/write。counts.py 独立使用 Callgrind 测 1 次减 0 次，包含额外外层循环，读写计数是模拟访问次数。与 wall time、硬件周期和缓存未命中分开解读。普通计时采用 os.clock 进程 CPU 时间。测试命令如下。

```bash
python3 micro_report.py
python3 counts.py "$C" "$BEFORE" "$WRITE" "$FIELDS"
```

矩阵初始化放在计时前，内层只有读取与算术，write/before 仍为 1.1055。纯算术、字段读取分别为 1.2013、1.1317。现有字段更新 1.1409，数组更新 0.9055。说明即使不执行表写入，修改共享解释器也可能影响性能。计时较短，不应把这些比值直接外推到真实项目。

纯算术 30 万次的指令数约 3090 万不变，数据写却从 120 万增至 180 万，约每次多两次。只读矩阵的指令数从 5576 万降至 5523 万，数据写从 416 万增至 516 万。MOVE 也从零次显式栈寻址变为两次。这些是非局部机器码变化的证据。另一方面，重复更新字段的指令从 8010 万降至 5460 万，读写也都减少，耗时却增加。访存次数无法单独解释全部结果。下一步应固定构建，在可用 PMU 上分离周期、分支、前端及存储转发等待，再用缩短操作数存活范围的结构性对照验证。当前没有真实硬件计数，不能断言是哪一种停顿。
