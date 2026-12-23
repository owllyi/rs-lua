# V5 表读取对照

对照 Lua 5.5.1 的 lvm.c、lvm.h 和 ltable.h。比较 7fcf68a 和 8c1df0c。两者使用普通 release full，未启用 PGO 或测试探针。

## 设计

原先解释器每次读取都会保存 PC、公布栈顶、进入通用元方法循环并恢复状态。普通表命中不会调用 Lua，也不移动栈。V5 现在按 C Lua 的顺序执行。

1. src/core/lvm/runtime/execute.rs 先取对象和键，SELF 仍先写接收者。src/core/ltm.rs 的 luaV_fastget 在整数键上使用 luaH_getint，其他键使用 luaH_get。它只复制值，不保留表槽地址。
2. 只有 nil 进入保护区。false 是有效的命中值。luaV_finishget 在每次转发时先查询元方法，再探测新目标。最后一个允许的目标也会查询一次，保留原有链长限制。
3. C 和 Rust 接口复用 luaV_get，和 VM 共用同一套查找与转发逻辑。src/core/ltable.rs 在将索引转换为 usize 前按 64 位检查数组范围。32 位目标尚未实测。
4. tests/vm_tables.lua 增加宽整数、浮点数等值键、false 命中、三次元方法让出和恢复测试。与 C Lua 分别运行同一脚本。

## 指令测量

使用 tools/table_read_ir.py 对照相同字节码。按 1 次与 5 次读取、1000 与 11000 次迭代做双差分并除以 40000。脚本校验循环体内实际操作码数量和输出。每次命中包含该字节码的分派成本，不能与每层非尾调用的 200 条目标直接比较。

短字符串独立分支实验 6e7db87 将字段读取从约 126 降至 120 条，但整数读取从约 75 增至 103 条，常量整数读取从约 71 增至 102 条。已撤回。6ced569 添加的内联提示对三组数据均无实质收益，也已撤回。下列记录中 v5-lua10 是原始版本，v5-lua11 是第一次实验构建，v5-lua14 是最终复测版本。

|操作码|C Lua|此前|当前|
|---|---:|---:|---:|
|GETTABLE 整数键|42.96|160.98|75.06|
|GETI|36.00|160.07|71.11|
|GETFIELD|59.01|168.95|125.94|

历史 while 基准两批为 400.937675 与 400.920275，路径合计 401，较上一版本 399 多两条。该基准未在重复调用路径上测试表读取。两种测量的结果都保留。

```text
luac 274d7c27efb1d4986a30806eaa6d3354333dc0741a46a3673a50b1fe8325d041
host lua d4fbd32a7d83c968e384a9ad8e55bd1951dadf85054d06306fd08dc5e2e53ea9
host v5-lua10 c1e63bd59b4ef8dd1da60dd0f74bccddd38bac0c57dcf6aae0efcaa3717e8196
host v5-lua11 dedb41536bb6c5bbd07e1c67750fc7d1a9dd0aa98a32edb892a6cdf94a9f2d43
GETTABLE lua [595561, 1315621, 768220, 3206839] Ir/hit 42.963975
GETTABLE v5-lua10 [1013470, 3453681, 1656685, 10536163] Ir/hit 160.981675
GETTABLE v5-lua11 [930585, 2520001, 1230016, 5818108] Ir/hit 74.9669
GETI lua [588708, 1238737, 732909, 2822932] Ir/hit 35.99985
GETI v5-lua10 [1012426, 3441076, 1652881, 10484260] Ir/hit 160.068225
GETI v5-lua11 [923580, 2474518, 1209381, 5597988] Ir/hit 70.941725
GETFIELD lua [612066, 1491777, 847937, 4087949] Ir/hit 59.007525
GETFIELD v5-lua10 [1020007, 3541840, 1698219, 10978059] Ir/hit 168.950175
GETFIELD v5-lua11 [978121, 3078967, 1482163, 8623197] Ir/hit 126.0047
luac 274d7c27efb1d4986a30806eaa6d3354333dc0741a46a3673a50b1fe8325d041
host v5-lua14 dedb41536bb6c5bbd07e1c67750fc7d1a9dd0aa98a32edb892a6cdf94a9f2d43
GETTABLE v5-lua14 [927718, 2517270, 1227889, 5819680] Ir/hit 75.055975
GETI v5-lua14 [925047, 2474103, 1206948, 5600369] Ir/hit 71.109125
GETFIELD v5-lua14 [978975, 3081055, 1483859, 8623448] Ir/hit 125.937725
luac 274d7c27efb1d4986a30806eaa6d3354333dc0741a46a3673a50b1fe8325d041
depth4.lc 1e0403a6b5e51ec63cb2ad7802181b6fd7b55a22701c28cfd3adc4d066267615
depth8.lc 83781be031ea474b79cef9754b5e18ec836ced3695d11a32c658054cfd12397b
host v5-lua14 dedb41536bb6c5bbd07e1c67750fc7d1a9dd0aa98a32edb892a6cdf94a9f2d43
batch 1 {(4, 1000): 3508469, (4, 11000): 30417162, (8, 1000): 5144129, (8, 11000): 48090329} Ir/layer 400.937675
class {'move_address': 126.0, 'conditional': 70.0, 'compare': 69.0, 'other': 63.0, 'stack': 59.0, 'transfer': 14.0}
function {'rs_lua::core::lvm::runtime::execute::luaV_execute': 316.0, 'rs_lua::core::ldo::prepare_call': 85.0}
residual -0.062325
paths including next dispatch {'MOVE': 38, 'RETURN1': 116, 'CALL': 204, 'GETUPVAL': 43}
batch 2 {(4, 1000): 3507981, (4, 11000): 30418030, (8, 1000): 5145898, (8, 11000): 48092758} Ir/layer 400.920275
class {'move_address': 126.0, 'conditional': 70.0, 'compare': 69.0, 'other': 63.0, 'stack': 59.0, 'transfer': 14.0}
function {'rs_lua::core::lvm::runtime::execute::luaV_execute': 316.0, 'rs_lua::core::ldo::prepare_call': 85.0}
residual -0.079725
paths including next dispatch {'MOVE': 38, 'RETURN1': 116, 'CALL': 204, 'GETUPVAL': 43}
```

## CPU 时间

tools/runtime_matrix.py 在 CPU 2 上每批随机交错执行 12 轮，种子 701 和 702。每轮输出与 C Lua 比对，报告同轮 CPU 时间比值的中位数和绝对中位差。原始数据见 v5-get-701.csv 和 v5-get-702.csv。仅 p06 属于正式矩阵，另三项用于定位表读取差异。本次没有对照冻结 main 或 0.1.1，也没有跨平台复测。

|用例|轮次|当前/此前|MAD|慢超 5% 次数|当前/C|MAD|慢超 5% 次数|
|---|---:|---:|---:|---:|---:|---:|---:|
|p06|12|0.629|0.038|0|2.576|0.196|12|
|field_read|12|0.603|0.014|0|2.918|0.464|12|
|accessors|12|1.020|0.151|6|2.508|0.372|12|
|index_calls|12|0.639|0.055|0|2.982|0.332|12|
|p06|12|0.626|0.041|0|2.830|0.162|12|
|field_read|12|0.610|0.036|0|2.576|0.251|12|
|accessors|12|0.974|0.056|2|2.213|0.217|12|
|index_calls|12|0.639|0.033|0|2.935|0.152|12|

前四行为第一批，后四行为第二批。数组读取耗时下降约 37%，混合字段读取下降约 39%，跨调用索引复制下降约 36%。accessors 两批方向不一致，且多个轮次偏慢，不能确认改善。四组均未达到 1.10。下一次应单独测量短函数调用和字段探测，避免把跨函数成本计到表查找上。

## 回归范围

8c1df0c 的 full 加 stack-probe 调试构建通过 49 项单元测试与 18 项调用帧测试。对应 release 构建通过 26 个官方脚本、两个辅助脚本和一个项目用例。gc.lua 和 gengc.lua 未运行私有 testC 检查。五组行为对照一致，堆检查 2826 次通过。

普通 release full 的 tests/vm_tables.lua 在 Memcheck 下报告零错误，明确、间接和可能丢失均为零。进程退出时仍可达 6 块、共 649 字节，尚未归因。上述结果只适用于该用例和本次构建。
