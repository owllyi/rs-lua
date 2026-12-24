# V6.14 取指合流实验

目的为检验 PC 的栈往返是否可通过取指结构消除，以及结果是否依赖表写入代码。Linux x86-64 普通 release full，不用 PGO。仅实验副本。未绑定硬件寄存器，没有修改 Lua 指令集或加入负载特判。

|程序|取指|表写入|
|---|---|---|
|before|V6|V6|
|write|V6|V6.11 write.patch|
|common|fetch.patch|V6|
|combined|fetch.patch|V6.11 write.patch|

基线 5654e03。原实现 src/core/lvm/runtime/execute.rs:117–147 在事件路径和普通路径中分别递增 PC，再汇合分派。实验保留中断、hook、窗口重建和 CHECKED 校验。在事件处理之后用 Code::enter 重新绑定到有效指令区间，先验证当前字，再由共用的 fetch_present 读取并递增 PC。普通路径仍依赖发布和跳转不变量。目标为减少合流点同时存活的值。是否改变寄存器分配要看实际生成的机器码。

## 方法

复用 V6.13 的热地址与专项计时方法。官方 luac 生成相同字节码，Callgrind 统计解释器自身的热地址，每个地址权重是每轮出现次数。显式 rsp 寻址排除 lea，不含经其他指针间接访问栈。独立进程 CPU 计时，两批各 12 轮，顺序随机。report.txt 列依次为热指令数、显式栈访问、相对 C 及相对 before 的配对中位数、对 before 按 CPU 分层重采样 95% 区间。matrix、update、repeat 前两列的 0 表示未统计。综合套件按场景配对取中位数，再组内和组间等权几何平均。扩展分不计压力组。paired.txt 每行前两项为分子和分母，第三、四项为乘上的第二个比值，末三列为估计值和分层重采样区间。区间只衡量计时波动。

## 复现步骤

从基线创建隔离副本，分别按表格应用补丁，使用 cargo build --locked --offline --release --features full --bin lua。工作目录为本目录。SUITE 指向 main 5a6f6dc 的 benchmarks/lua-suite，PACK 为 full/meta.json 对应库集合。重跑会覆盖本地结果，建议使用新副本。

```bash
set -- "$LUAC" "$C" "$BEFORE" "$WRITE" "$COMMON" "$COMBINED"
python3 hot.py "$@"
python3 timebench.py "$@"
python3 report.py >report.txt
python3 "$SUITE/run.py" full --cpus 2,3 --rounds 7 --ms 10 --pack "$PACK" --extra --stress C="$C" before="$BEFORE" write="$WRITE" common="$COMMON" combined="$COMBINED" repeat="$BEFORE"
for ref in C before write; do
  python3 "$SUITE/report.py" full --reference "$ref" > "$ref.csv"
done
python3 paired.py >paired.txt
```

两新构建分别与官方 C 对照 vm_compare、vm_control、vm_control_matrix、vm_fetch、vm_iteration、vm_tables、table_writes、table_borders、table_reserve、dispatch_edges 通过，各通过 tests/interrupt.py 的 17 项检查。未覆盖固定外部字节码缓冲区的完整回归、三种接口、Windows 或 PGO。

## 热路径结果

write 在 0xb9028 将下一条指令地址存至 8(%rsp)。common 在 0xb8f0b 用 lea 直接把下一地址放在 r8，combined 在 0xb920b 生成同类指令。add4 中 write 每轮有五次 PC 写栈和五次对应回读，combined 只剩一次从 0x10(%rsp) 到 rdi 的其他读操作。说明两种写入实现下都可生成无需该 PC 栈往返的取指路径。不能推出其他优化级别或架构必然分配同样的寄存器。

## 消除 PC 栈往返的代价

|四次累加|解释器每轮热指令|显式栈访问|短测相对 C|
|---|---:|---:|---:|
|C|173|0|1|
|before|241|0|1.047|
|write|241|11|1.368|
|common|253|1|1.328|
|combined|253|1|1.154|

common 和 combined 每轮五次取指，每次都额外执行一次从 0x18(%r10) 读至 r13 的加载和一次用 lea 计算跳转表基址的操作。before 使用常驻 r11 的跳转表基址。两项合计解释新增 12 条中的 10 条（相对 before 的取指到间接跳转片段每次从 18 条变为 20 条）。PC 的驻留不代表所有核心状态都能驻留。

shape.py 对 common 和 combined 的热地址列表保留权重，忽略直接跳转目标及 RIP 相对位移，再按地址顺序比较。add4 的 89 个地址中仅有一个栈槽偏移不同，另有未比较的代码地址、跳转距离和布局。此结果无法直接确认分支预测或缓存问题，实际 CPU 事件需硬件计数。

长测命令为 python3 long.py "$LUAC" "$C" "$BEFORE" "$COMMON" "$COMBINED" 和 python3 long_report.py。改用 common 作为分母和重复对照，固定两个 CPU 各 16 轮，每轮四次累加循环 400 万次或矩阵外层 640 次。矩阵没有独立热地址跟踪。

## 综合结果

36 项 × 6 角色 × 2 批 × 7 轮，3024 条计时，校验一致。对官方 C 的扩展综合耗时为 before 1.3233、write 1.3739、common 1.3240、combined 1.3046、repeat 1.3321。独立按相应分母配对后，common/before 为 1.0089 [0.9905, 1.0229]，combined/write 为 0.9498 [0.9291, 0.9754]，交互比值 0.9484 [0.9292, 0.9821]。调整取指在 write 上有收益，在原 V6 上未证实。combined/before 为 0.9886 [0.9728, 1.0024]。对象池下降 16.1%，矩阵和闭包分别增加 3.6% 与 3.5%，单项只作探索。保持基线，不合入。

长样本 320 条，combined/common 在 add4 为 0.8077 [0.7788, 0.8410]，矩阵为 0.8660 [0.8039, 0.8927]。重复 common 分别为 0.9930 和 1.0043。add4 的时间差在相同热指令计数和栈寻址计数下仍存在。before 对 C 仅 1.0507，仍快于 combined 的 1.1281。下一步应保持运算与寄存器选择固定，独立改变函数对齐和代码布局，再分离栈槽位置的影响。尚无硬件计数，不能认定是分支预测、缓存或存储转发。
