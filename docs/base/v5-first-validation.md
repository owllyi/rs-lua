# V5 首次集成验证

运行时代码固定在 `1515f15`，操作码索引见 `d6205ac`。Linux x86-64，Lua 5.5.1。此记录保留首个可比较的结果，未通过性能验收。

## 行为及内存

Release 双接口加 stack-probe 构建在 tools/official.py 中通过 26 个官方脚本、2 个依赖脚本和 1 个项目用例。gc.lua 和 gengc.lua 未启用私有 testC 检查。此范围不等于完整官方内部测试。控制流和调用帧轨迹、分派边界、控制矩阵、字符串边界与 C 一致。

tests/c/checkmemory.c 通过 2826 次探针。该程序单独运行 Memcheck，分配和释放各 54944 次，报告零错误、无泄漏。未据此推断其他路径安全。

cstack.lua 暴露两个独立问题。按 ldebug.c 的 luaG_runerror 恢复消息分配前的 GC 检查，先把借用的名称复制到临时缓冲。随后对齐 ldo.c 的 resume 和 ccall，首次进入协程使用已增加的深度检查上限。两端输出均为 516 字节，tracegc 各输出一个点。

## 调用指令成本

普通 release 构建使用 `--no-default-features --features full`，无 PGO、无 stack-probe。用 tools/base_ir.py 和 Callgrind 对同一 luac 输出进行深度 4 与 8、循环 1000 与 11000 的双差分。以下单位为每新增一层非尾调用的动态 Ir。两批均核对返回值。

|指标|C Lua|V5|差值|
|---|---:|---:|---:|
|第一批|183.0511|502.902825|319.851725|
|第二批|183.034525|503.06245|320.027925|
|解释器函数内重复指令|128|363|235|
|调用准备及栈预留|55|140|85|
|比较与条件跳转|30|161|131|
|栈相关指令|18|75|57|

函数和指令分类是同一批样本的两个视角，不能相加。重复地址按 objdump 符号归类，内联代码归入宿主函数。未进行 Lackey 独立路径核验。当前结果超过每层 200 的门槛，也不能直接换算成时间比。

下一步按字节码核查解释器中重复的验证、状态重载和寄存器溢出，再检查调用准备和容量检查。先区分加载时已证明的条件与重入后必须重新建立的条件。保留对不可信字节码、栈迁移和回调的安全约束。正式耗时矩阵、冻结 main 和 0.1.1 对照、跨平台及长测仍待完成。

## 原始差分记录

```text
luac 274d7c27efb1d4986a30806eaa6d3354333dc0741a46a3673a50b1fe8325d041
depth4.lc 1e0403a6b5e51ec63cb2ad7802181b6fd7b55a22701c28cfd3adc4d066267615
depth8.lc 83781be031ea474b79cef9754b5e18ec836ced3695d11a32c658054cfd12397b
host lua d4fbd32a7d83c968e384a9ad8e55bd1951dadf85054d06306fd08dc5e2e53ea9
batch 1 {(4, 1000): 1658021, (4, 11000): 12566200, (8, 1000): 2416345, (8, 11000): 20646568} Ir/layer 183.0511
class {'move_address': 85.0, 'other': 42.0, 'stack': 18.0, 'conditional': 16.0, 'compare': 14.0, 'transfer': 8.0}
function {'luaV_execute': 128.0, 'luaD_precall': 55.0}
residual 0.0511
batch 2 {(4, 1000): 1659052, (4, 11000): 12566093, (8, 1000): 2417044, (8, 11000): 20645466} Ir/layer 183.034525
class {'move_address': 85.0, 'other': 42.0, 'stack': 18.0, 'conditional': 16.0, 'compare': 14.0, 'transfer': 8.0}
function {'luaV_execute': 128.0, 'luaD_precall': 55.0}
residual 0.034525
luac 274d7c27efb1d4986a30806eaa6d3354333dc0741a46a3673a50b1fe8325d041
depth4.lc 1e0403a6b5e51ec63cb2ad7802181b6fd7b55a22701c28cfd3adc4d066267615
depth8.lc 83781be031ea474b79cef9754b5e18ec836ced3695d11a32c658054cfd12397b
host v5-plain-lua 3c81cb129a4cd6d2f89210a24794514646ab761e3c5a02369bde968f607055b4
batch 1 {(4, 1000): 4089012, (4, 11000): 36798552, (8, 1000): 6132562, (8, 11000): 58958215} Ir/layer 502.902825
class {'move_address': 163.0, 'other': 84.0, 'conditional': 81.0, 'compare': 80.0, 'stack': 75.0, 'transfer': 20.0}
function {'rs_lua::core::lvm::runtime::execute::luaV_execute': 363.0, 'rs_lua::core::ldo::prepare_call': 114.0, 'rs_lua::core::ldo::reserve': 26.0}
residual -0.097175
batch 2 {(4, 1000): 4088499, (4, 11000): 36796859, (8, 1000): 6129158, (8, 11000): 58960016} Ir/layer 503.06245
class {'move_address': 163.0, 'other': 84.0, 'conditional': 81.0, 'compare': 80.0, 'stack': 75.0, 'transfer': 20.0}
function {'rs_lua::core::lvm::runtime::execute::luaV_execute': 363.0, 'rs_lua::core::ldo::prepare_call': 114.0, 'rs_lua::core::ldo::reserve': 26.0}
residual 0.06245
```
