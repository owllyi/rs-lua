# V5 帧切换与返回成本

从 71690be 开始，比较普通 release full，无 PGO。Lua 5.5.1 作为参考，固定为相同 luac 编译的 depth4 和 depth8。每层指令按 tools/base_ir.py 的双差分计算，并以 Lackey 校验重复地址。每个处理器包括到下一条分派的路径。原始记录附后。

|提交|处理方式|MOVE|GETUPVAL|CALL|RETURN1|合计|
|---|---|---:|---:|---:|---:|---:|
|参考|C Lua|21|22|97|43|183|
|71690be|原始对照|38|43|204|116|401|
|8a4e41c|沿调用帧链切换|38|43|200|116|397|
|8c66968|固定返回数量|38|43|200|109|390|
|327bd4d|改变边界判断表达式，已撤回|38|43|202|110|393|
|32e0ae6|在 8c66968 基础上分开普通调用和尾调用|39|43|187|108|377|

## 改动及保护条件

- 对照 lvm.c 的 startfunc、returning 和 ret，解释器沿子帧和 previous 切换。线程仍发布当前帧，调试版本检查两者一致。普通调用的动态栈顶由 prepare 在读取函数前检查。尾调用在关闭上值前检查栈顶。
- RETURN0 和 RETURN1 按固定返回数展开同一段逻辑。保留返回 Hook、可关闭槽和开放上值检测、多返回值协议、补 nil 和结果容量检查。
- 范围判断实验减少比较和条件跳转，同时增加移动与地址计算指令。总指令多 3 条，恢复原检查，保留 PC 边界测试。
- 对照 luaD_precall 和 luaD_pretailcall。调用入口分别处理返回数量和隐藏参数位移，编译期区分是否复用当前帧。目标解析、元方法、栈扩容、分配后重定位仍共用一份实现。没有增加按脚本内容或热度选择的分支。

重复路径成本下降约 6%。与 C 相差的 194 条里，CALL 多 90，RETURN1 多 65，另两项共多 39。路径中包含共享的下一次分派，不能把全部差额归因于调用帧结构。目标仍为每层不超过 200 条。

## 原始记录

```text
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
luac 274d7c27efb1d4986a30806eaa6d3354333dc0741a46a3673a50b1fe8325d041
depth4.lc 1e0403a6b5e51ec63cb2ad7802181b6fd7b55a22701c28cfd3adc4d066267615
depth8.lc 83781be031ea474b79cef9754b5e18ec836ced3695d11a32c658054cfd12397b
host v5-lua15 32100f04d65880db9342bddc5a4a0fbe0d837e4568bb9e1dc1f99ef818b1b98f
batch 1 {(4, 1000): 3487684, (4, 11000): 30189871, (8, 1000): 5106199, (8, 11000): 47686414} Ir/layer 396.9507
class {'move_address': 127.0, 'conditional': 69.0, 'compare': 68.0, 'other': 63.0, 'stack': 58.0, 'transfer': 12.0}
function {'rs_lua::core::lvm::runtime::execute::luaV_execute': 312.0, 'rs_lua::core::ldo::prepare_call': 85.0}
residual -0.0493
paths including next dispatch {'MOVE': 38, 'RETURN1': 116, 'CALL': 200, 'GETUPVAL': 43}
batch 2 {(4, 1000): 3488490, (4, 11000): 30186420, (8, 1000): 5106981, (8, 11000): 47686231} Ir/layer 397.033
class {'move_address': 127.0, 'conditional': 69.0, 'compare': 68.0, 'other': 63.0, 'stack': 58.0, 'transfer': 12.0}
function {'rs_lua::core::lvm::runtime::execute::luaV_execute': 312.0, 'rs_lua::core::ldo::prepare_call': 85.0}
residual 0.033
paths including next dispatch {'MOVE': 38, 'RETURN1': 116, 'CALL': 200, 'GETUPVAL': 43}
luac 274d7c27efb1d4986a30806eaa6d3354333dc0741a46a3673a50b1fe8325d041
depth4.lc 1e0403a6b5e51ec63cb2ad7802181b6fd7b55a22701c28cfd3adc4d066267615
depth8.lc 83781be031ea474b79cef9754b5e18ec836ced3695d11a32c658054cfd12397b
host v5-lua16 39a8052be3d2b8724d026bee5149c03d6f2ca11830b35f749f1eb75a8a9f5213
batch 1 {(4, 1000): 3460706, (4, 11000): 29889726, (8, 1000): 5051663, (8, 11000): 47080781} Ir/layer 390.00245
class {'move_address': 127.0, 'conditional': 68.0, 'compare': 66.0, 'other': 61.0, 'stack': 57.0, 'transfer': 11.0}
function {'rs_lua::core::lvm::runtime::execute::luaV_execute': 305.0, 'rs_lua::core::ldo::prepare_call': 85.0}
residual 0.00245
paths including next dispatch {'MOVE': 38, 'RETURN1': 109, 'CALL': 200, 'GETUPVAL': 43}
batch 2 {(4, 1000): 3460322, (4, 11000): 29890458, (8, 1000): 5048767, (8, 11000): 47081453} Ir/layer 390.06375
class {'move_address': 127.0, 'conditional': 68.0, 'compare': 66.0, 'other': 61.0, 'stack': 57.0, 'transfer': 11.0}
function {'rs_lua::core::lvm::runtime::execute::luaV_execute': 305.0, 'rs_lua::core::ldo::prepare_call': 85.0}
residual 0.06375
paths including next dispatch {'MOVE': 38, 'RETURN1': 109, 'CALL': 200, 'GETUPVAL': 43}
luac 274d7c27efb1d4986a30806eaa6d3354333dc0741a46a3673a50b1fe8325d041
depth4.lc 1e0403a6b5e51ec63cb2ad7802181b6fd7b55a22701c28cfd3adc4d066267615
depth8.lc 83781be031ea474b79cef9754b5e18ec836ced3695d11a32c658054cfd12397b
host v5-lua17 cf380eca3c14797858154fde8f42d584a1aee70c527cd30978404d399096730b
batch 1 {(4, 1000): 3468051, (4, 11000): 29980633, (8, 1000): 5069945, (8, 11000): 47301255} Ir/layer 392.9682
class {'move_address': 133.0, 'other': 65.0, 'conditional': 64.0, 'compare': 62.0, 'stack': 58.0, 'transfer': 11.0}
function {'rs_lua::core::lvm::runtime::execute::luaV_execute': 308.0, 'rs_lua::core::ldo::prepare_call': 85.0}
residual -0.0318
paths including next dispatch {'MOVE': 38, 'RETURN1': 110, 'CALL': 202, 'GETUPVAL': 43}
batch 2 {(4, 1000): 3467922, (4, 11000): 29977742, (8, 1000): 5071973, (8, 11000): 47298825} Ir/layer 392.9258
class {'move_address': 133.0, 'other': 65.0, 'conditional': 64.0, 'compare': 62.0, 'stack': 58.0, 'transfer': 11.0}
function {'rs_lua::core::lvm::runtime::execute::luaV_execute': 308.0, 'rs_lua::core::ldo::prepare_call': 85.0}
residual -0.0742
paths including next dispatch {'MOVE': 38, 'RETURN1': 110, 'CALL': 202, 'GETUPVAL': 43}
luac 274d7c27efb1d4986a30806eaa6d3354333dc0741a46a3673a50b1fe8325d041
depth4.lc 1e0403a6b5e51ec63cb2ad7802181b6fd7b55a22701c28cfd3adc4d066267615
depth8.lc 83781be031ea474b79cef9754b5e18ec836ced3695d11a32c658054cfd12397b
host v5-lua18 ed0b0f030797ba98bf6bf0b3bae536abf3dbae4b5027e75201dbeb6b30154b80
batch 1 {(4, 1000): 3390239, (4, 11000): 29097267, (8, 1000): 4930541, (8, 11000): 45719251} Ir/layer 377.04205
class {'move_address': 121.0, 'conditional': 66.0, 'compare': 63.0, 'other': 60.0, 'stack': 56.0, 'transfer': 11.0}
function {'rs_lua::core::lvm::runtime::execute::luaV_execute': 297.0, 'rs_lua::core::ldo::prepare::<false>': 80.0}
residual 0.04205
paths including next dispatch {'MOVE': 39, 'RETURN1': 108, 'CALL': 187, 'GETUPVAL': 43}
batch 2 {(4, 1000): 3388089, (4, 11000): 29098215, (8, 1000): 4929152, (8, 11000): 45716315} Ir/layer 376.925925
class {'move_address': 121.0, 'conditional': 66.0, 'compare': 63.0, 'other': 60.0, 'stack': 56.0, 'transfer': 11.0}
function {'rs_lua::core::lvm::runtime::execute::luaV_execute': 297.0, 'rs_lua::core::ldo::prepare::<false>': 80.0}
residual -0.074075
paths including next dispatch {'MOVE': 39, 'RETURN1': 108, 'CALL': 187, 'GETUPVAL': 43}
```

## CPU 时间对照

tools/runtime_matrix.py 绑定 CPU 2，使用 801、802 两个种子，每批 12 轮。每轮用 C Lua 校验结果，按同轮比值取中位数和绝对中位差。当前为 32e0ae6，此前为 71690be。前四行对应 v5-frame-801.csv，后四行对应 v5-frame-802.csv。p05、p07 属于正式矩阵，另外两项为专项诊断。未在这里对照冻结 main 和 0.1.1。

|用例|轮次|当前/此前|MAD|慢超 5% 次数|当前/C|MAD|慢超 5% 次数|
|---|---:|---:|---:|---:|---:|---:|---:|
|p05|12|0.917|0.097|2|1.745|0.257|12|
|p07|12|0.898|0.099|2|1.550|0.170|11|
|tail_switch|12|1.113|0.142|7|2.701|0.229|12|
|accessors|12|0.924|0.124|3|2.148|0.574|12|
|p05|12|0.941|0.059|1|1.523|0.404|9|
|p07|12|0.919|0.133|4|1.625|0.168|12|
|tail_switch|12|1.016|0.099|6|2.436|0.511|12|
|accessors|12|0.864|0.080|1|2.256|0.143|12|

两批普通及闭包调用的耗时中位数均有下降。tail_switch 两批反向，需额外检查。取 tests/lua/tail_switch.lua，将递归深度改为命令行参数，保持四参数轮换及断言，用相同 luac 编译一次后分别运行 1003 和 11003 层。每多一层完整循环，C Lua 约 328 条，基线约 715 条，当前约 709 条。该测试还执行轮换、比较和减法，不能与上文非尾调用的基准直接相减。计数下降没有保证时间下降。

```text
lua 1003 totals: 858212
lua 11003 totals: 4137004
v5-lua14 1003 totals: 1498510
v5-lua14 11003 totals: 8648826
v5-lua16 1003 totals: 1497107
v5-lua16 11003 totals: 8648794
v5-lua18 1003 totals: 1493890
v5-lua18 11003 totals: 8584013
```

单独复测 tail_switch，保持相同 CPU 和主机，改用种子 803、804。原始数据在 v5-frame-803.csv 和 v5-frame-804.csv。两次配对中位数分别为 1.054 和 0.961，12 轮中分别有 7 轮和 4 轮慢超 5%。未确认稳定改善，仍有回退风险。

## 回归与后续

32e0ae6 在 full 加 stack-probe 的调试构建通过 50 项单元测试和 19 项调用帧测试。新增 tests/vm_tail_results.lua 单独在 C Lua 和普通 release full 运行通过。覆盖返回零值和单个 nil、补位、调用宿主、可调用对象、调用与返回 Hook、协程让出再恢复。full 加 stack-probe 的 release 构建通过 26 个官方脚本、2 个辅助脚本和 1 个项目用例，gc.lua、gengc.lua 未使用私有 testC。五组行为对照一致，堆检查 2826 次通过。

把四条 Lackey 路径从末尾按地址逆序比较，V5 四者共享最后 21 条，CALL 与 RETURN1 还共享此前 42 条。C 的 CALL 与 RETURN1 共享最后 15 条。编译器可在不同地址重复生成相同工作，因此不能将共享长度直接视为可删除的成本。下一步优先检查换帧后重建栈基址、代码边界、Hook 状态的指令，保留外部重入和栈迁移后的动态检查。

## 换帧入口逐条核算

32e0ae6 的普通 full 构建中，从 CALL 与 RETURN1 共有的换帧入口到四路共有的分派入口之前，按实际执行顺序分组。地址为本次二进制的相对地址，重新链接后需重新定位。

| 首地址 | 工作 | 每次指令 |
|---|---|---:|
| ba534 | 帧指针和 Lua 帧类型 | 5 |
| b68c2 | 函数槽、闭包类型、原型 | 6 |
| b68de | 加载指令流和 savedpc、计算末端、范围与对齐检查、暂存 | 14 |
| b6924 | trap 分支和保存原型、代码首址 | 5 |
| b6960 | 重新取得 base、检查寄存器窗口 | 9 |
| b6986 | 保存下一段需要的状态 | 3 |

合计 42 条，每层往返两次。即便假设全部免费，377 减 84 仍有 293 条。C 的 lvm.c 在 returning 也要装载闭包、PC 和 base，因此真实可节省量更低。单独删掉换帧检查无法达标。

1a3e502 对 prepare 添加普通内联提示，两批每层 376.94625 和 376.9734。prepare 仍独立占 80 条，解释器占 297 条，四条路径均未缩短。已在 27f8a6c 撤回。此实验仅说明编译器未采纳提示，不能据此推断实际内联没有收益。

e7e6583 用安全切片迭代器取代指针取指，两批每层 400.014725 和 399.96705。MOVE 和 GETUPVAL 不变，CALL 从 187 到 199，RETURN1 从 108 到 119。新增 23 条均在换帧相关路径，prepare 仍为 80 条。已撤回。两项均为指令归因实验，未据此推断耗时。

## 按动态执行区间对账

针对 32e0ae6 与 C Lua 5.5.1 的同一个非尾调用样本，按每个处理器入口到下一次间接跳转计数。为避免两端 trap 检查位置不同带来的错分，把换帧与后续取指合并。每条指令只记一次。

| 执行区间 | C | V5 | 增量 |
|---|---:|---:|---:|
| CALL 内部从被调准备函数入口至 ret | 55 | 80 | 25 |
| CALL 其余部分，止于公共换帧入口之前 | 27 | 44 | 17 |
| RETURN1 止于公共换帧入口之前 | 28 | 45 | 17 |
| 两次换帧到下次分派 | 30 | 126 | 96 |
| MOVE 与 GETUPVAL 各自的主体 | 27 | 40 | 13 |
| 两次不换帧的取指分派 | 16 | 42 | 26 |
| 合计 | 183 | 377 | 194 |

C 的 CALL 第 18 条为 call，第 73 条为 ret。V5 对应第 32、112 条。两次换帧分别取 C 的末 15 条和 V5 的末 63 条。普通取指从 C 的 1ee0c 或 21173 开始共 8 条，V5 从 b6998 开始共 21 条。编译器可将同一语义移至相邻区间，以上反映执行位置，不能把各项增量等同于可删除的检查。换帧及取指分派合计解释 122/194 的差额。

### 拆分宿主与元方法入口

7e1fc29 参考 precallC，将宿主调用与扩展 __call 的实现隔离出 prepare。两批每层 377.08715 和 377.019925，四条路径及准备函数成本均未变化。普通 release full 固定 CPU 2，每个种子独立交错 12 轮。以下为逐轮 CPU 时间比的中位数、绝对中位差和超过 1.05 的轮数。前四行为种子 921，后四行为 922。

|场景|轮数|相对 32e0ae6|MAD|轮数 >1.05|相对 C|MAD|轮数 >1.05|
|---|---:|---:|---:|---:|---:|---:|---:|
|p05|12|0.998|0.047|2|1.576|0.160|12|
|p07|12|0.931|0.059|3|1.597|0.080|12|
|tail_switch|12|0.945|0.119|4|2.256|0.180|12|
|accessors|12|1.050|0.109|6|2.020|0.226|12|
|p05|12|0.964|0.071|3|1.578|0.157|11|
|p07|12|0.967|0.064|0|1.604|0.102|12|
|tail_switch|12|1.076|0.164|7|2.549|0.287|12|
|accessors|12|0.966|0.082|2|1.951|0.149|12|

p07 两批中位数有改善，但尾调用和访问器的变化方向不一致，且未降低指令数。撤回该实验，不将耗时变化归因于准备函数缩短。

## 固定调用窗口的两个等价判定

validate.rs 在发布原型前验证 A、B、C。执行时仍保留边界检查，避免把安全性完全交给代码来源。A 是函数槽，B 为含函数的参数窗口长度，C 是返回数量加一。B 或 C 为零时对应动态范围。尾调用的 C 另有用途。设 R 是从 A 起的可用槽数，A 超界由函数槽检查拒绝。

- 4f26471 同时修改验证器和解释器，普通调用要求 max(1, B, C 饱和减一) ≤ R，尾调用要求 max(1, B) ≤ R。两批 378.979175 和 379.1194。CALL 从 187 增至 189，其他三条路径不变。每层条件分支少 2 条，但其他类指令多 4 条，净增 2 条。已在 c05331c 撤回。
- f2ac078 仅修改普通 CALL。在 A 合法后直接检查 B ≤ R 且 C ≤ R + 1。R 在 1 至 255 之间，不存在加一溢出。动态 top、可替换范围、搬栈和宿主调用检查不变。

分别用独立 Rust 程序遍历 CALL 与 TAILCALL、B/C 各 0 至 255、R 从 0 到 255，每版 33,554,432 种组合。与原谓词逐项一致。第二版尾调用保持原代码，枚举中只核对其原有规则。此处验证的是数值条件，不覆盖 Hook 和栈迁移行为。

第二版两批 376.92145 和 376.96015。CALL 从 187 降至 186，但 RETURN1 从 108 升至 109，净收益为零。撤回。两版均未进入耗时验收，不能据指令数断言运行时间变化。

## 逐指令事件检查

参考 lvm.c 的 vmfetch，使用一个公共事件分支。V5 仍需要逐指令读取 CLI_INTERRUPT。主循环每次读取一次，若观察到中断则先原子认领。认领失败仍按原 trap 决定是否执行 traceexec，只有执行 Hook 后才刷新 base。trap 与中断标志仍各自独立，未修改 Lua 状态布局和信号处理器。

| 提交 | 判断方式 | 第一批 Ir | 第二批 Ir | MOVE | GETUPVAL | CALL | RETURN1 |
|---|---|---:|---:|---:|---:|---:|---:|
|32e0ae6|分别判断|约 377|约 377|39|43|187|108|
|3822c72|先转布尔再合并|389.88805|389.945575|42|47|190|111|
|87b84e6|直接合并整数掩码|368.8516|369.087825|38|42|184|105|

第二个候选相对基线每层少 4 条条件分支、4 条比较和 10 条栈操作，另增加 2 条移动和 8 条其他运算，净减 8 条。栈操作变化与编译产物相关，不能推断换工具链后仍有同样幅度。C 和三个 Rust 构建分别跑过 tests/interrupt.py 的 17 个场景，包括报告 ready 前开启每条指令计数 Hook 的循环。

普通 release full 固定 CPU 2，每批 12 轮交错，逐轮 CPU 耗时比。前四行种子 951，后四行 952。原始数据见同目录 v5-frame-951.csv、v5-frame-952.csv。

|场景|轮数|相对 32e0ae6|MAD|轮数 >1.05|相对 C|MAD|轮数 >1.05|
|---|---:|---:|---:|---:|---:|---:|---:|
|p05|12|0.991|0.066|3|1.479|0.083|12|
|p07|12|0.878|0.036|0|1.455|0.110|12|
|tail_switch|12|0.949|0.155|4|2.138|0.213|12|
|accessors|12|0.972|0.080|3|1.918|0.139|12|
|p05|12|1.030|0.133|6|1.464|0.294|12|
|p07|12|0.918|0.070|2|1.525|0.112|12|
|tail_switch|12|0.941|0.203|4|2.146|0.393|12|
|accessors|12|0.975|0.096|3|2.043|0.122|12|

p07 配对中位数下降约 12% 和 8%。p05 两批方向不一致，尾调用和访问器的离散度高于变化幅度，不认定稳定加速。没有一项达到 C 的 1.10 倍要求。这是候选筛选，未比较 main 或 0.1.1，未使用 PGO。

保留 87b84e6。full 加 stack-probe 调试构建通过 50 项单元和 19 项调用帧测试。对应 release 构建通过五组行为对照、2826 次堆检查、26 个官方脚本、2 个辅助脚本和 1 个项目用例。未覆盖私有 testC。普通 full 下仅对 vm_tail_results.lua 做了 Memcheck，零错误，三类丢失均为零。

## 新帧起点与恢复地址

Lua 5.5.1 的 lvm.c:1213–1219 在 startfunc 刷新 trap，再与 returning 共用 savedpc 加载。ldo.rs 中普通调用与尾调用紧接 Target::install 返回 Call::Lua，两者的 savedpc 都是原型起始地址。3efcdcb 尝试只在这两条边直接取得代码首址，其他入口继续检查 savedpc。未修改 Hook、协程的 finishOp 或栈容量校验。

两批普通 full 每层 388.98465、388.9925。相对 87b84e6，MOVE 38→40、GETUPVAL 42→44、CALL 184→186、RETURN1 105→119。条件分支和比较各少 1 条，栈操作从 46 增至 58，净增 20 条。未进入耗时验收。撤回分流，保留与 C 一致的统一 savedpc 入口。

tests/vm_tail_results.lua 增加带逐指令和调用返回 Hook 的两次挂起与恢复。C、87b84e6 和 3efcdcb 均返回 25，副作用顺序均为 2,5,7,11，未重复执行入口。

## 恢复 PC 的字节偏移实验

以 c50e824 的普通 full 复测为基准。f8ab24a 尝试把起点、终点和指令边界的判断合为一次比较。以字节偏移循环右移两位，未对齐的低位进入最高两位，超过任何合法指令切片的长度。仍从原切片指针恢复地址来源。

两批每层 378.904675 和 379.0049。条件分支和比较各少 4 条，但移动寻址多 8 条，其他运算多 6 条，栈操作和转移各多 2 条，净增 10 条。CALL 和 RETURN1 各多 5 条。未进入耗时验收。ecbaf4f 恢复原范围和对齐检查，保留 7be6073 的边界回归。独立 rustc 测试在候选和回退后各通过两项，包含 171 个子切片的 12483 个地址判定。

## 强制内联调用准备（7cfff7c，已撤回）

基于 9fc164a 对 prepare_call 与 prepare 同时使用 inline(always)。普通 full 的两批 Ir/layer 为 343.0278 和 342.94495，原版约 375。CALL 188→153，RETURN1 108→111，MOVE 37 和 GETUPVAL 42 不变。栈类 55→41，独立 prepare 的六对 push/pop 消失。text 增加 160 字节。52 项库测试与 19 项 vm_frames 通过。vm_frame_lifetime、vm_return、vm_tail_results、vm_control_matrix、vm_arith_matrix 与 C 输出相同。

CPU 2，runtime_matrix.py 每批 12 轮配对中位数，括号为比上版慢超过 5% 的轮数。

|场景|候选/上版 4801|候选/上版 4802|候选/C 4801|候选/C 4802|
|---|---:|---:|---:|---:|
|p01|1.045 (4)|1.063 (7)|1.885|1.910|
|p04|1.029 (5)|1.067 (7)|2.086|1.999|
|p05|1.032 (5)|1.025 (2)|1.540|1.534|
|p06|1.106 (9)|1.127 (10)|2.028|1.983|
|p07|1.015 (2)|1.014 (3)|1.589|1.600|

p06 第二批达到回退门槛。两批五项耗时中位数均未改善。Ir 来自独立的深度差分程序，不等同于 p05 或 p07 的 CPU 成本。撤回内联提示，保留实验提交供对照。后续应分别测量同一负载的动态指令与耗时，避免跨用例归因。

## 同字节码复核 9b8c72b 与 7cfff7c

用 tools/v5_same_chunk.py（VG_ROOT 已设置，taskset -c 2，依次传官方 src、保留版、内联版、加载器）生成[原始记录](v5-same-chunk.csv)。官方 luac 编译 p05、p06、p07 的两个规模。每个规模三个解释器使用同一 SHA256 字节码。18 次 Callgrind 采样按 65536 与 32768 次之差除以 32768，抵消启动和固定建表成本。另有 216 次原生 CPU 时间测量，每次执行同一块 32 遍并断言每遍结果，12 轮随机交错。计时含每遍建表，p06 只读一或两遍，原始矩阵读 60 遍，不能替代原始矩阵。计时和计数在不同进程采集。

|场景|Ir C/保留/内联|条件分支 C/保留/内联|模拟间接分支失误 C/保留/内联|内联/保留 CPU 中位数 小/大|
|---|---|---|---|---|
|p05 普通调用|289/582/552|24/94/92|5/6/6|0.984/0.986|
|p06 数组|108/213/215|11/37/37|0/3/3|1.034/1.035|
|p07 闭包|336/676/646|27/110/108|8/9/9|0.985/0.996|

保留版每轮条件分支多 26 至 83 次，但模拟条件预测失误差分均接近零。内联版 p07 每轮多约 1 次模拟条件预测失误。模拟器并非实际硬件计数器。内联没有改变数组循环的模拟分支失误次数，无法用该指标解释之前的计时回退。缩短后的数组实验仍有同方向差异，但两种规模均只有 5/12 轮慢超过 5%，未复现原矩阵的回退幅度。保留撤回决定。

下一步按字节码路径对账条件分支，优先找同一调用帧重复验证的条件。仅当可证明没有中间修改、栈迁移或重入时才合并检查。
