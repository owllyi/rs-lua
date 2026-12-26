# R2 隔离实验

只在一次性临时导出中运行。没有向正式解释器增加编译选项。使用 R0 同一工具链、同一链接配置及 base。D 指向可覆盖的独立 R0 临时目录，内含 base 和源码，C、VG 为绝对路径，按需配置 VALGRIND_LIB。执行前核对本机允许的核编号。所有变体均从 79da01f 的四个源文件重新生成，不能用于保存手工修改。脚本不处理源码中的其它变更。

```sh
export D C VG
T=tools/v8/r2
bash "$T/build.sh" A B AB
python3 "$T/semantic.py" "$D" "$C"
python3 "$T/grid.py" "$D" "$C" A B AB >"$D/grid.csv"
bash "$T/time.sh"
python3 "$T/stats.py" "$D" >"$D/stats.csv"
python3 "$T/retest.py" "$D" "$C" closure combat events matrix motion objects orders parseini pool scheduler >"$D/long.csv"
python3 "$T/longstats.py" "$D/long.csv" >"$D/longstats.csv"
```

A 展开帧内两条循环。只有入口 events 为零时，已发布程序的存储类别保证整个当前帧的 jump! 使用原 transfer 分支。生成器把此处模式条件常量化，另一份循环完整保留原检查。PF_FIXED 从检查路径进入，换帧重新判断。原子中断、hook、伴随字和栈窗口恢复仍由原分支处理。原生程序调用不能改变已发布字节码。R1 的 Issued 只在 A、AB 启用。

B 单独使用 V6 循环。通过数值标签读取无重入比较结果，保留栈顶与 PC 发布。SETI 命中时直取数组位置，SETFIELD 对短串跳过通用键分类，沿用原槽语义和屏障。未改变原始算术表达式，成功后的跳转证明单列在 A 中。AB 使用同一 B 处理体。B 和 AB 在导出目录内会报告旧 luaH_pset 入口未使用的警告。不要直接应用生成源码。

grid 复用 R0 的 64 个输入，取 Callgrind totals 差分，A/B/AB 不能套用基线绝对地址。time 采用标准套件真实计时版本，不使用 Ir 的去计时输入。stats 在每批每一轮直接计算比值，先取单项中位，再按等权组求几何平均。interaction 为 AB×V6/(A×B)。复测列表是事先关心的七项加首测任一批相对 V6 绝对偏差超过 10% 的项。复测单独校准，用本批同一工作量对照，不覆盖首测。

补充动态反汇编统计使用 python3 tools/v8/r2/machine.py "$D" >"$D/machine.csv"。按每个二进制的 luaV_execute 地址范围单独解析，跳过子调用汇总行。test2 是立即数 2 的寄存器位测试，需结合指令语义解释。rsp 是含 (%rsp 的寻址形式，包括可能的地址计算。都不能直接等同于 CHECKED 检查数或实际内存流量。
