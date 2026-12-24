# V6.13 取指路径与表写入的跨路径影响

Linux x86-64，Xeon Platinum 8573C。基线 f3a1a00，普通 release full，无 PGO。实验未修改产品。固定二进制见 hashes.txt，前四个 Rust 版本复用 V6.12。before 是未改动的 V6，write 仅用 V6.11 write.patch，jump 是 V6.10 integer.patch 加 V6.11 jump.patch，both 为 jump 加 write。split 在 write 上仅把 src/core/ltm.rs 的 probe_set 从强制内联改为禁止内联。

## 判别方法

使用官方 Lua 5.5.1 luac 生成相同字节码，分别交给所有程序。hot.py 用 Callgrind 按地址记录解释器自身每轮执行的指令。hot.csv 是按地址排序的热指令集合，weight 为循环每轮次数，非执行顺序。只计 luaV_execute 内达到 16000 次的地址，忽略启动和冷路径。timebench.py 单独计时，矩阵先构造再计时。两批分别固定 CPU 2 和 3，每批随机交错 12 轮，repeat 为 before 原文件。每轮校验结果。进程 CPU 时间用 os.clock。report.txt 依次为解释器热指令数、显式 rsp 寻址次数、对 C、对 before、后者按 CPU 分层重采样 2000 次的 95% 区间。没有跟踪的用例与 repeat 前两列为 0，表示未统计。

## 取指证据

before 的 add 路径在 0xb8e10 从 r12 取指后将 r12 加 4，接着在 0xb8e18 将它复制到 r8。write 在 0xb9020 同样取指并递增，0xb9028 将 r12 存至 8(%rsp)。0xbb08e 和 0xbda79 分别重新读回 r12。add 每轮两次取指，恰好多两次写入。add4 中写入五次，空循环一次。该增量按实际取指次数变化，即便程序没有写表也会发生。jump 与 both 可作独立对照。此处是解释器 PC 的寄存器分配变化，不是 Lua 数据栈扩容。

## 反证与限制

|每轮循环|before 热指令 / 栈访问|write|split|write 对 before 耗时|split 对 before 耗时|
|---|---:|---:|---:|---:|---:|
|空循环|57 / 0|57 / 3|56 / 3|1.105|1.016|
|一次加法|103 / 0|103 / 5|103 / 7|1.111|0.940|
|四次加法|241 / 0|241 / 11|244 / 19|1.259|0.984|
|数组读取累加|164 / 4|163 / 11|166 / 16|1.367|1.087|

split 在 0xb8a18 仍将 r12 写入 (%rsp)。它的 add4 栈寻址更多，但配对耗时回到基线波动范围。其字段更新比基线少 31.7%，只读矩阵却多 11.7%。重复基线个别项目波动达一成，不能用单项排名选版本。两轮分类证据应分开看。

- 机器码已经证明了纯算术循环新增的写入来自 PC 暂存，且分派路径对编译布局敏感。
- 尚无真实 PMU 证据证明存储转发、分支预测或前端停顿中的哪一项主导耗时。split 同时改变布局、调用和寄存器分配，不能归因给单一因素。当前环境只枚举到软件、断点和 msr 事件源。
- 继续试验应固定操作码语义、锁定二进制，在支持硬件计数的环境下按取指次数归一化周期、分支失败和存储转发等待。至少对照 before、write、split，特别保留 add4 反例。没有跨负载收益前不将禁止内联或强制内联定为通用规则。

## 复现

普通构建命令 cargo build --release --features full --bin lua。split 从基线按序应用 ../v611/write.patch 和 probe.patch。10 组脚本 vm_compare、vm_control、vm_control_matrix、vm_fetch、vm_iteration、vm_tables、table_writes、table_borders、table_reserve、dispatch_edges 对照 C 输出一致。未验证其他接口、PGO、完整官方套件或 Windows。下列命令在本目录执行，SUITE 指向 main 5a6f6dc 的 benchmarks/lua-suite，PACK 对应 meta.json 中的库集合。程序路径均为绝对路径。

```bash
set -- "$LUAC" "$C" "$BEFORE" "$WRITE" "$JUMP" "$BOTH" "$SPLIT"
python3 hot.py "$@"
python3 timebench.py "$@"
python3 report.py >report.txt
python3 "$SUITE/run.py" replay --cpus 2,3 --rounds 7 --ms 12 --pack "$PACK" --extra --stress C="$C" before="$BEFORE" write="$WRITE" split="$SPLIT" repeat="$BEFORE"
for ref in C before write; do
  python3 "$SUITE/report.py" replay --reference "$ref" > "replay-$ref.csv"
done
python3 paired.py
```

paired.py 默认读取本次 full，复跑可改为 replay。综合比值取每项配对中位数，再按组等权几何平均，不计压力组。paired.txt 每行前两个名称为分子和分母，后面的 C C 是相消的单位因子。末三列为配对值和按 CPU 分层、按轮重采样的 95% 区间。

## 综合结论

36 项 × 5 角色 × 2 批 × 7 轮，2520 条，全部校验相同。相对 C，before 1.3368、write 1.3773、split 1.3344、repeat 1.3213。各分母独立配对，不能直接相除。write/before 为 1.0250 [1.0063, 1.0406]，再次观察到单独写入补丁回退。split/before 为 1.0088 [0.9857, 1.0353]，不能确认快于基线。战斗更新和对象池分别少 10.6% 和 7.2%，矩阵和闭包分别多 13.6% 和 6.6%，为探索性单项结果。保留基线。
