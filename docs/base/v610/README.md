# V6.10 战斗更新差距分解与整数比较实验

基线 49900cf，Linux x86-64，普通 release full，无 PGO。只保留实验补丁，未改运行时。数据指向两个问题，整数比较过早进入保护区，表写入命中仍有较长的通用路径。单独调整前者没有稳定综合收益。

## 原差距分解

run.py 使用 V6.9 的迭代器直达探针与官方 Lua 5.5.1。每次更新 128 个对象 × 32 轮。对照 N 数字循环与 I 迭代器、A 连续数组与 K 字符串字段、B 分支截零与 M 调用 math.max。校验得分相等。机器指令为 Callgrind 差分，重复 8 次减 1 次，除以 7。时间另测 16 轮。summary.py 按六种替换顺序平均分配交互项。

|差距来源|额外指令，万|占原差距|
|---|---:|---:|
|数字循环、数组、分支截零仍有的差距|200.8|57.4%|
|改用迭代器|80.1|22.9%|
|改用字符串字段|41.9|12.0%|
|改用 math.max|27.1|7.7%|
|合计|350.0|100%|

第一行含数组读写、初始化、比较、算术和分派。各项是换写 Lua 程序后的边际差异，不能当作函数耗时占比。字符串键、布局和 GC 会影响数字。独立 4096 次能量更新只用局部变量仍多 85.3 万条，换成数组多 161.5 万，换成字段多 195.0 万。该简化循环不等于完整战斗。

## 同一份官方字节码

ops.py 和 branch.py 用官方 luac 生成并核对操作码。每轮执行 9 份与 1 份语句的指令数之差除以 32768，含关联跳转，比较条件固定为假。下表为近似动态指令。

|操作|C|V6.9 直达探针|
|---|---:|---:|
|MOVE|21|29|
|ADDI|27|39|
|GETI / GETFIELD|36 / 59|61 / 94|
|SETI / SETFIELD|47 / 73|140 / 210|
|GEI / LT|32 / 36|190 / 164|
|TEST|27|77|

src/core/lvm/runtime/execute.rs:191 的 protect 会保存状态、更新栈顶、结束当前窗口并刷新。第 453、477 行在判别整数前就执行保护。官方 lvm.c 的 op_orderI 在整数和浮点路径直接比较。integer.patch 仅把整数顺序比较移出保护，非整数沿用原路径，无新增 unsafe。另见第 337 行的写入共用探测、ltable.rs:579 和 :767 的键规范化和通用槽搜索。写入的具体成本仍需分解。

## 重新构建的普通版本

两侧都不用探针。change.csv 的 GEI 从 190 降至 92，LT 从 164 降至 95。vm_compare、scan_compare、dispatch_edges、table_writes 与 C 输出一致。36 项 × 2 批 × 6 轮 × 4 角色，1728 条，返回值通过。扩展耗时对 C 从 1.320 到 1.336，同轮配对为 1.010，重复基线 0.995。战斗配对 0.954，重复基线 0.961。未证实整体加速，不能据短测判定稳定退化。部分计时与其他核心的 Callgrind 重叠。

compare.txt 复用 v69/combat.py，首个 C 标签在此特指修改前，guard 和 direct 都是修改后普通程序。单次采样中 write_slot 和 raw_equal 的开销增加，抵消部分收益。balance.py 用 32 组字段名轮换，差分扣除载入开销。轮换时 744 万降至 703 万，显式整数键构造时 724 万降至 684 万，接近每次少 98 × 4096 条的预测。这里 array 是显式整数键，不能保证物理数组布局。未直接统计哈希冲突，无法据此认定碰撞为原因。

下一步先在同一构建计数已有槽写入的键分类、查找次数和屏障成本，区分整数与短字符串。再对照 C 的条件跳转，检查为何 TEST 也多约 50 条。保留元方法、GC 和非法字节码检查。先按多组键分布和跨负载复测，再决定是否改动运行时。

## 复现

使用 v69 文档的 ITER、官方 C 和 LUAC、main 5a6f6dc 的 SUITE 文件。BEFORE 和 AFTER 为两个隔离副本的 cargo build --release --features full --bin lua，仅后者在仓库根执行 git apply docs/base/v610/integer.patch。哈希见 full/meta.json。以下命令在本目录执行，会覆盖数据文件。

```bash
taskset -c 2 python3 run.py "$C" "$ITER" "$SUITE"
python3 summary.py
python3 ops.py "$C" "$ITER" "$LUAC"
python3 branch.py "$C" "$ITER" "$LUAC"
python3 branch.py "$BEFORE" "$AFTER" "$LUAC" change.csv
python3 ../v69/combat.py "$BEFORE" "$AFTER" "$SUITE" >compare.txt
python3 balance.py "$C" "$BEFORE" "$AFTER" "$SUITE"
python3 "$(dirname "$SUITE")/run.py" replay --cpus 2,3 --rounds 6 --ms 10 --pack "$PACK" --extra --stress C="$C" before="$BEFORE" after="$AFTER" repeat="$BEFORE"
```
