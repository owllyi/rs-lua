# V5 调用路径的三次对照

目标为每层非尾调用的动态 Ir ≤ 200。Linux x86-64，普通 release full，未使用 PGO。基于同一 Lua 5.5.1 luac 生成的 depth4 和 depth8 字节码。按 tools/base_ir.py 取 1000 与 11000 次的双差分。两批均核对结果。另用 Lackey 在 24 次 depth8 上采集分派路径，要求四条路径的指令地址多重集合与 Callgrind 的高频差分完全相等。表中路径都包括下一次分派。

|版本|MOVE|GETUPVAL|CALL|RETURN1|重复路径合计|
|---|---:|---:|---:|---:|---:|
|C Lua 5.5.1|21|22|97|43|183|
|1515f15|51|56|266|130|503|
|e69f79c|47|52|228|127|454|
|54351e1|47|52|210|127|436|
|a2e2308|39|44|204|117|404|

三次修改依次叠加，差值只代表该次修改在前一版本上的效果，不能推算其独立贡献。

1. 让 Code::fetch 完成普通取指的末端检查。Hook 仍在发出事件前检查 PC。按 luaD_checkstackaux 与 luaD_growstack 分离容量检查和栈扩容，保留迁移、错误预留和溢出处理。
2. 加载时 validate::executable 递归校验参数、槽数和变参头。执行期保留调试断言。已有后继帧时不跨分配边界，仅在分配后继帧时恢复函数槽并重查闭包。保留动态栈容量、开放捕获和待关闭槽检查。
3. 将操作数解码移至各自分派分支。MOVE 的机器码此前也提取 C 字段。该轮每层机器栈相关指令由 76 降至 63，比较及条件跳转仍合计 139。

当前重复路径比 C 多 221 条，CALL 与 RETURN1 共解释 181 条。下一步应区分换帧重建、动态保护和编译器寄存器分配成本。不能把全部差异归因于 Rust 安全检查。其他工作负载须独立评估。

## 原始记录

使用本地 Valgrind 和动态加载器，Lackey 映射偏移为 0x4800000。偏移只适用于本次环境。

```text
luac 274d7c27efb1d4986a30806eaa6d3354333dc0741a46a3673a50b1fe8325d041
depth4.lc 1e0403a6b5e51ec63cb2ad7802181b6fd7b55a22701c28cfd3adc4d066267615
depth8.lc 83781be031ea474b79cef9754b5e18ec836ced3695d11a32c658054cfd12397b
host lua d4fbd32a7d83c968e384a9ad8e55bd1951dadf85054d06306fd08dc5e2e53ea9
batch 1 {(4, 1000): 1657743, (4, 11000): 12567808, (8, 1000): 2418559, (8, 11000): 20649151} Ir/layer 183.013175
class {'move_address': 85.0, 'other': 42.0, 'stack': 18.0, 'conditional': 16.0, 'compare': 14.0, 'transfer': 8.0}
function {'luaV_execute': 128.0, 'luaD_precall': 55.0}
residual 0.013175
paths including next dispatch {'MOVE': 21, 'RETURN1': 43, 'CALL': 97, 'GETUPVAL': 22}
batch 2 {(4, 1000): 1659998, (4, 11000): 12567558, (8, 1000): 2418130, (8, 11000): 20647586} Ir/layer 183.0474
class {'move_address': 85.0, 'other': 42.0, 'stack': 18.0, 'conditional': 16.0, 'compare': 14.0, 'transfer': 8.0}
function {'luaV_execute': 128.0, 'luaD_precall': 55.0}
residual 0.0474
paths including next dispatch {'MOVE': 21, 'RETURN1': 43, 'CALL': 97, 'GETUPVAL': 22}
luac 274d7c27efb1d4986a30806eaa6d3354333dc0741a46a3673a50b1fe8325d041
depth4.lc 1e0403a6b5e51ec63cb2ad7802181b6fd7b55a22701c28cfd3adc4d066267615
depth8.lc 83781be031ea474b79cef9754b5e18ec836ced3695d11a32c658054cfd12397b
host v5-plain-lua 3c81cb129a4cd6d2f89210a24794514646ab761e3c5a02369bde968f607055b4
batch 1 {(4, 1000): 4089932, (4, 11000): 36796565, (8, 1000): 6133168, (8, 11000): 58963861} Ir/layer 503.1015
class {'move_address': 163.0, 'other': 84.0, 'conditional': 81.0, 'compare': 80.0, 'stack': 75.0, 'transfer': 20.0}
function {'rs_lua::core::lvm::runtime::execute::luaV_execute': 363.0, 'rs_lua::core::ldo::prepare_call': 114.0, 'rs_lua::core::ldo::reserve': 26.0}
residual 0.1015
paths including next dispatch {'MOVE': 51, 'RETURN1': 130, 'CALL': 266, 'GETUPVAL': 56}
batch 2 {(4, 1000): 4088886, (4, 11000): 36797070, (8, 1000): 6132445, (8, 11000): 58963050} Ir/layer 503.060525
class {'move_address': 163.0, 'other': 84.0, 'conditional': 81.0, 'compare': 80.0, 'stack': 75.0, 'transfer': 20.0}
function {'rs_lua::core::lvm::runtime::execute::luaV_execute': 363.0, 'rs_lua::core::ldo::prepare_call': 114.0, 'rs_lua::core::ldo::reserve': 26.0}
residual 0.060525
paths including next dispatch {'MOVE': 51, 'RETURN1': 130, 'CALL': 266, 'GETUPVAL': 56}
luac 274d7c27efb1d4986a30806eaa6d3354333dc0741a46a3673a50b1fe8325d041
depth4.lc 1e0403a6b5e51ec63cb2ad7802181b6fd7b55a22701c28cfd3adc4d066267615
depth8.lc 83781be031ea474b79cef9754b5e18ec836ced3695d11a32c658054cfd12397b
host v5-lua7 1eace1d04c17abcf2112e6324379c51d49b10f27373833c833af92b66b6d5f43
batch 1 {(4, 1000): 3823544, (4, 11000): 33882737, (8, 1000): 5671710, (8, 11000): 53888971} Ir/layer 453.9517
class {'move_address': 144.0, 'conditional': 76.0, 'compare': 75.0, 'stack': 71.0, 'other': 71.0, 'transfer': 17.0}
function {'rs_lua::core::lvm::runtime::execute::luaV_execute': 351.0, 'rs_lua::core::ldo::prepare_call': 103.0}
residual -0.0483
paths including next dispatch {'MOVE': 47, 'RETURN1': 127, 'CALL': 228, 'GETUPVAL': 52}
batch 2 {(4, 1000): 3824937, (4, 11000): 33882537, (8, 1000): 5669473, (8, 11000): 53890180} Ir/layer 454.077675
class {'move_address': 144.0, 'conditional': 76.0, 'compare': 75.0, 'other': 71.0, 'stack': 71.0, 'transfer': 17.0}
function {'rs_lua::core::lvm::runtime::execute::luaV_execute': 351.0, 'rs_lua::core::ldo::prepare_call': 103.0}
residual 0.077675
paths including next dispatch {'MOVE': 47, 'RETURN1': 127, 'CALL': 228, 'GETUPVAL': 52}
luac 274d7c27efb1d4986a30806eaa6d3354333dc0741a46a3673a50b1fe8325d041
depth4.lc 1e0403a6b5e51ec63cb2ad7802181b6fd7b55a22701c28cfd3adc4d066267615
depth8.lc 83781be031ea474b79cef9754b5e18ec836ced3695d11a32c658054cfd12397b
host v5-lua8 5d99c0100681caf4c9d09e9cb69ae7bd7afe8737b32a1e9731833158a955cd51
batch 1 {(4, 1000): 3734283, (4, 11000): 32894066, (8, 1000): 5508928, (8, 11000): 52107220} Ir/layer 435.962725
class {'move_address': 138.0, 'stack': 76.0, 'conditional': 70.0, 'compare': 69.0, 'other': 67.0, 'transfer': 16.0}
function {'rs_lua::core::lvm::runtime::execute::luaV_execute': 351.0, 'rs_lua::core::ldo::prepare_call': 85.0}
residual -0.037275
paths including next dispatch {'MOVE': 47, 'RETURN1': 127, 'CALL': 210, 'GETUPVAL': 52}
batch 2 {(4, 1000): 3732607, (4, 11000): 32893446, (8, 1000): 5507387, (8, 11000): 52109168} Ir/layer 436.02355
class {'move_address': 138.0, 'stack': 76.0, 'conditional': 70.0, 'compare': 69.0, 'other': 67.0, 'transfer': 16.0}
function {'rs_lua::core::lvm::runtime::execute::luaV_execute': 351.0, 'rs_lua::core::ldo::prepare_call': 85.0}
residual 0.02355
paths including next dispatch {'MOVE': 47, 'RETURN1': 127, 'CALL': 210, 'GETUPVAL': 52}
luac 274d7c27efb1d4986a30806eaa6d3354333dc0741a46a3673a50b1fe8325d041
depth4.lc 1e0403a6b5e51ec63cb2ad7802181b6fd7b55a22701c28cfd3adc4d066267615
depth8.lc 83781be031ea474b79cef9754b5e18ec836ced3695d11a32c658054cfd12397b
host v5-lua9 5171f20a5ed90753241034c0eb8f5cbb21dc0462d03c091196e5e01475f13f82
batch 1 {(4, 1000): 3531463, (4, 11000): 30660529, (8, 1000): 5177267, (8, 11000): 48464912} Ir/layer 403.964475
class {'move_address': 125.0, 'conditional': 70.0, 'compare': 69.0, 'other': 63.0, 'stack': 63.0, 'transfer': 14.0}
function {'rs_lua::core::lvm::runtime::execute::luaV_execute': 319.0, 'rs_lua::core::ldo::prepare_call': 85.0}
residual -0.035525
paths including next dispatch {'MOVE': 39, 'RETURN1': 117, 'CALL': 204, 'GETUPVAL': 44}
batch 2 {(4, 1000): 3532179, (4, 11000): 30659121, (8, 1000): 5177055, (8, 11000): 48467295} Ir/layer 404.08245
class {'move_address': 125.0, 'conditional': 70.0, 'compare': 69.0, 'other': 63.0, 'stack': 63.0, 'transfer': 14.0}
function {'rs_lua::core::lvm::runtime::execute::luaV_execute': 319.0, 'rs_lua::core::ldo::prepare_call': 85.0}
residual 0.08245
paths including next dispatch {'MOVE': 39, 'RETURN1': 117, 'CALL': 204, 'GETUPVAL': 44}
```

## 时间复测

使用 tools/runtime_matrix.py 在 CPU 2 上以 5191、5192 为种子。每批每项 12 轮，所有返回值均与 C 一致。before 为 1515f15，after 为 a2e2308。用各轮 CPU 时间比值的中位数、绝对中位差和慢超 5% 的轮次报告。两批顺序列出。仅比较首版 V5 和当前修改，未覆盖冻结 main、0.1.1、四个 JSON 管线和墙钟时间，不能作为正式验收。原始记录见同目录 v5-time-5191.csv 和 v5-time-5192.csv。

|用例|轮次|当前/首版|MAD|慢超 5%|当前/C|MAD|慢超 5%|
|---|---:|---:|---:|---:|---:|---:|---:|
|p01|12|0.944|0.026|1|3.550|0.128|12|
|p04|12|1.026|0.051|4|3.924|0.345|12|
|p05|12|0.888|0.046|1|1.794|0.117|11|
|p06|12|0.935|0.060|1|4.422|0.458|12|
|p07|12|0.910|0.013|1|1.762|0.024|12|
|gc_inc|12|0.991|0.106|4|1.514|0.090|11|
|gc_gen|12|0.977|0.049|0|1.351|0.053|12|
|coroutine|12|0.916|0.085|5|2.400|0.178|12|
|p01|12|0.931|0.042|0|3.364|0.112|12|
|p04|12|0.995|0.065|3|3.713|0.229|12|
|p05|12|0.968|0.171|5|1.754|0.238|12|
|p06|12|0.969|0.104|4|4.685|0.720|12|
|p07|12|0.903|0.125|3|1.840|0.175|12|
|gc_inc|12|1.008|0.091|5|1.366|0.216|12|
|gc_gen|12|1.011|0.091|4|1.417|0.125|12|
|coroutine|12|0.945|0.075|2|2.435|0.225|12|

## 数值循环后续实验 7fcf68a

对齐 lvm.c 中 FORPREP 和 FORLOOP 的写入范围。初始化仍按三个槽位写入，迭代时整数仅更新计数和索引，浮点仅更新索引。保留 Hook 修改槽位后的类型检查。下列耗时以 a2e2308 为上一版，CPU 2、种子 510，五轮只作初筛。原始数据见 v5-time-510.csv。

|用例|轮次|当前/上一版|MAD|慢超 5%|当前/C|MAD|慢超 5%|
|---|---:|---:|---:|---:|---:|---:|---:|
|p01|5|0.808|0.093|0|2.640|0.416|5|
|p04|5|0.772|0.047|0|2.759|0.177|5|
|p05|5|1.006|0.065|2|1.780|0.062|5|
|p06|5|0.910|0.268|1|3.794|0.791|5|
|p07|5|1.021|0.045|2|1.843|0.096|5|

历史 while 差分不执行数值 for。其 404 → 399 的变化只能说明编译布局也发生变化，不能作为数值循环本身的直接收益。数组访问离散度高，函数调用两个场景也未表现出稳定提升。仍需单独测试通用表访问和调用帧切换。

```text
luac 274d7c27efb1d4986a30806eaa6d3354333dc0741a46a3673a50b1fe8325d041
depth4.lc 1e0403a6b5e51ec63cb2ad7802181b6fd7b55a22701c28cfd3adc4d066267615
depth8.lc 83781be031ea474b79cef9754b5e18ec836ced3695d11a32c658054cfd12397b
host v5-lua10 c1e63bd59b4ef8dd1da60dd0f74bccddd38bac0c57dcf6aae0efcaa3717e8196
batch 1 {(4, 1000): 3497694, (4, 11000): 30297350, (8, 1000): 5124103, (8, 11000): 47882635} Ir/layer 398.9719
class {'move_address': 127.0, 'conditional': 70.0, 'compare': 69.0, 'other': 63.0, 'stack': 56.0, 'transfer': 14.0}
function {'rs_lua::core::lvm::runtime::execute::luaV_execute': 314.0, 'rs_lua::core::ldo::prepare_call': 85.0}
residual -0.0281
paths including next dispatch {'MOVE': 38, 'RETURN1': 115, 'CALL': 203, 'GETUPVAL': 43}
batch 2 {(4, 1000): 3497677, (4, 11000): 30294684, (8, 1000): 5122570, (8, 11000): 47883116} Ir/layer 399.088475
class {'move_address': 127.0, 'conditional': 70.0, 'compare': 69.0, 'other': 63.0, 'stack': 56.0, 'transfer': 14.0}
function {'rs_lua::core::lvm::runtime::execute::luaV_execute': 314.0, 'rs_lua::core::ldo::prepare_call': 85.0}
residual 0.088475
paths including next dispatch {'MOVE': 38, 'RETURN1': 115, 'CALL': 203, 'GETUPVAL': 43}
```

7fcf68a 验证记录：普通双接口运行边界样例与 C 一致。双接口加 stack-probe 的调试构建通过 49 个单元测试和 18 个 vm_frames 测试。相同特性的 release 通过 26 个官方脚本、两个辅助脚本及一个项目用例，gc.lua 与 gengc.lua 未运行私有 testC 检查。五组对照均一致，包含 vm_control_matrix.lua 的 8500 行输出。堆检查通过 2826 次。此前的 Memcheck 结论仅适用于首版，未转用于当前二进制。
