# V6.11 条件跳转和已存在键写入

基线 99b4623。普通 Linux x86-64 release full，无 PGO。所有改动在隔离副本中构建，保留补丁供复核。未改运行时。

## 动态指令归因

用官方 Lua 5.5.1 的 luac 编译，所有程序执行相同字节码。Callgrind 对每个地址的执行次数做差，每轮从 1 条增加至 9 条同类语句，4096 轮，差值除以 32768。保留接近整次执行的地址，按函数汇总，和全程序指令差核对，误差低于 1 条。GEI、TEST 含条件为假时的配套跳转。下表针对固定命中输入，不代表每种键和分支方向。

|操作|C|before|integer|jump|both|
|---|---:|---:|---:|---:|---:|
|MOVE|21|29|29|29|28|
|GEI|32|190|92|73|73|
|TEST|27|77|79|60|60|
|SETI|47|140|140|138|101|
|SETFIELD|73|210|210|208|129|
|GETFIELD|59|94|94|94|91|

trace.csv 的 after 是 integer。variants.csv 为后两个构建。stack_mem 是显式 rsp 间接寻址的近似计数，不能直接当作寄存器溢出。jumps 包括无条件跳转，不表示预测失败。other_mem 为其余括号寻址近似值，lea 不计入。函数自身计数受内联影响。

1. GEI 的 190 条中，luaV_order 只有 39 条，解释器自身 151 条。integer 去掉整数保护和通用比较后，解释器只剩 92 条，栈寻址从 24 次降至 5 次。约 59 条净减少在调用方。源码见 execute.rs:191、477。
2. validate.rs:199–205 已验证比较后紧跟 JMP。execute.rs:485 再用 code.rs:101 附近的 fetch 从指针恢复索引并检查边界、操作码。jump 对已验证且不可变程序复用 fetch_present。CHECKED 保持原检查。GEI、TEST 均再少 19 条。其余差距仍包含分派、解码和跳转状态处理。复用 unsafe 入口需要单独复核发布、恢复和回调不变量。
3. SETFIELD 的 210 条中，解释器占 107，write_slot 65、main 18、raw_equal 20。C 的解释器占 43，luaH_psetshortstr 占 30。两侧差距分别为 64 和 73 条。SETI 则为解释器 107 加 write_slot 33，C 共 47 条。见 ltable.rs:579、767 和官方 lvm.c:1385、1400。
4. both 在 jump 上尝试数组范围直接命中和现有短字符串查找，保留原有写屏障，未命中仍走原路径。短字符串未命中可能重复查找。SETFIELD 消除了三个独立调用，但栈寻址仍有 32 次，与 before 的 22+10 持平。下一步优先查解释器持有的操作数和键值生存期，不能将剩余成本全部归给安全检查。

## 验证

两个新构建与 C 对照 vm_compare、vm_control、vm_control_matrix、vm_fetch、vm_iteration、vm_tables、table_writes、table_borders、table_reserve、dispatch_edges 通过。vm_control_trace 需要协程驱动，直接运行官方解释器也会报协程外 yield，改为协程运行后五个程序均第六次 resume 返回 50。未做完整官方套件、三接口及 Windows 验证。

## 复现

从基线依次应用 ../v610/integer.patch、jump.patch、write.patch，每步用 cargo build --release --features full --bin lua 单独保存。哈希见 full/meta.json。在本目录执行以下命令，SUITE 指向 main 5a6f6dc 的 benchmarks/lua-suite，PACK 为 meta.json 对应库集合。需要 GNU objdump 和 Valgrind。

```bash
python3 trace.py "$LUAC" "$C" "$BEFORE" "$INTEGER"
python3 trace.py "$LUAC" "$JUMP" "$BOTH"
python3 "$SUITE/run.py" replay --cpus 2,3 --rounds 8 --ms 12 --pack "$PACK" --extra --stress C="$C" before="$BEFORE" integer="$INTEGER" jump="$JUMP" both="$BOTH" repeat="$BEFORE"
for ref in C before integer jump; do
  python3 "$SUITE/report.py" replay --reference "$ref" > "replay-$ref.csv"
done
```

## 综合耗时判定

36 项 × 6 角色 × 2 批 × 8 轮，3456 条计时，校验通过。扩展综合不含压力组。各列使用相应分母独立配对再汇总，不宜直接相除。

|程序|对 C|对 before|
|---|---:|---:|
|before|1.3311|1|
|integer|1.3358|1.0076|
|jump|1.3391|1.0091|
|both|1.3168|0.9980|
|重复 before|1.3364|0.9976|

both 两批对 before 分别 0.9832、1.0034，战斗单项分别 1.0221、0.9158。无法确认净收益。both 对 jump 为 0.9855，但没有独立写入组，不能推出单独引入写入改动的收益。下一次优先补独立写入组和重复布局，对比控制组波动。暂不合入。
