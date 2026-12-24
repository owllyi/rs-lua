# V6.18 已有键写入的固定成本与碰撞成本

沿用 V6.16 Linux x86-64 full 普通 release，C Lua 5.5.1 原版、V6 原版、fetch 和 patch（V6.16 的 f0、x0）。后两者 VM 入口地址相同，唯一源码变量为 V6.11 write.patch。无 PGO。只测已有键、整数值、无元表。

运行 python3 probe.py C V6 fetch patch。每个名字用可执行文件路径替换。单字节字符串哈希的低两位由共同项与字符加常数后的低两位异或产生，四槽下 abcd 必分开、aeim 必碰撞，与随机种子无关。见 src/core/lstring.rs 251、ltable.rs 316 和 C lstring.c 的 luaS_hash、ltable.c 的 hashstr。四个键依次插入，链顺序 a m i e。8192 轮展开 9 与 1 次的 Callgrind Ir 差除以 65536，含少量脚本解析成本。ir.csv 只列部分函数自耗，不能把未列函数算进 VM。time.csv 为随机顺序 9 轮 os.clock，每轮 120 万次写入，检查最终值。计时为单布局探索，不能预测综合收益。

|场景|C Ir|V6 Ir|fetch Ir|patch Ir|C / V6 / fetch / patch 中位 ns|
|---|---:|---:|---:|---:|---|
|数组|47|140|174|112|3.71 / 9.95 / 12.45 / 8.71|
|单字段|73|210|222|183|6.20 / 16.97 / 17.47 / 14.14|
|链首 a|73|210|222|183|5.59 / 17.30 / 16.17 / 12.98|
|m|82|252|264|194|6.15 / 21.00 / 22.12 / 14.20|
|i|91|294|306|205|7.63 / 23.93 / 24.39 / 13.70|
|e|100|336|348|216|8.91 / 27.98 / 30.47 / 16.10|

每多跨一节点 V6 增加 42 条，write_slot 增加 17，raw_equal 增加 25。C 增加 9，patch 增加 11。因而短串专用查找能消除大部分碰撞增量。无碰撞时 patch 仍比 C 多 110 条。

运行 python3 trace.py luac C V6 patch，用官方 luac 输出相同字节码，按地址差分复核（沿用 V6.11）。trace.csv 中 SETI 的 93 条差额由 VM 内 60 和 write_slot 33 构成。SETFIELD 的 137 条差额由 VM 内 64 和外部 73 构成，外部是 65 + 20 + 18 对 30。VM 自耗包含内联操作，不能全部归于分派。SETI 在 VM 内显式 rsp 寻址从 1 增至 23，跳转从 6 增至 15。patch 去掉查槽调用后仍有 27 次 rsp 寻址。该分类不等价于寄存器溢出计数。

下一实验应在 src/core/lvm/runtime/execute.rs 328 的合流点之前保留 SETI 的整数信息，对照 C ltable.h 的 luaH_fastseti，直接使用数组标记判断已有槽，未命中回到完整语义。保留 src/core/ltable.rs 796 的写屏障、nil 和元方法检查。用相同取指方式对照，复核 GETI、GETFIELD 及综合负载。暂不合入旧补丁。
