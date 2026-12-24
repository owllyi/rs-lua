# V6.2 浮点循环回边与数据依赖

基线 1d92b59。Linux x86-64 Intel Xeon 8573C，Rust 1.100.1，Lua 5.5.1。普通 release full，隔离副本仅生成 rlib 与 CLI。不改正式运行时。核心结论是同一槽的连续更新会放大传值方式差异，但本机完整 VM 没有复现目标平台的大幅退化。

## 完整 VM

官方 lvm.c 第 273 行 floatforloop 读取步长、上限和索引，仅在继续时更新索引。Rust src/core/lvm/runtime/execute.rs 第 529–565 行在回边还要处理动态标签、错误和事件。对照保留这些保护及步长方向比较。

沿用 v62-loop 的 base、lazy（延迟读取）、outline（浮点函数不内联）、pair（两者组合）原始二进制。另从 lazy 派生 forced 强制内联整个函数，scalar 内联校验，仅将三个 f64 传给独立函数并返回 Option<f64>。Linux 反汇编中原独立函数 82 字节，scalar 的 next_float 41 字节，输入 xmm0–2，输出 eax 和 xmm0，无栈访问。此特征不保证跨编译器成立。

下表为相对同轮 base 的耗时比。两核各十轮，七个宿主、四个用例共 560 条。逐次校验结果。check.lua 与官方对比浮点正负步长、非精确小数、零步长错误、协程恢复、调试改写。另对照 dispatch_edges、while_dispatch、slots。

|构建|浮点|整数|数组|异或|
|---|---:|---:|---:|---:|
|lazy|1.1370|1.1146|1.1599|1.1914|
|pair|1.0229|0.9211|0.9109|0.8625|
|forced|0.9915|0.9992|1.0464|1.1459|
|scalar|1.0621|0.9681|1.1179|0.8610|

缩小函数没有保证更快。forced、scalar 的浮点相对 C 仍为 1.4508、1.5855。两者都出现其他负载回退。仅单次构建布局，不合入。

## 隔离实验

每次执行 800 万次 double 加一。固定调用和返回，索引地址由同一条掩码计算决定。掩码 0 反复读取刚写入的值，掩码 3 在同一缓存行的四个独立槽之间轮换。全部校验最终值。gpr 用通用寄存器搬运位模式到栈，xmm 用浮点寄存器搬运到栈，两个被调函数都从栈读取并用 addsd 运算，均经内存返回。regin 用浮点寄存器传入，regboth 再改为寄存器返回。为机制探针，未模拟完整 ABI、标签检查或分派。四槽只用于控制依赖距离，不能用于重排 Lua 循环。

首轮 192 条。单槽下 gpr/xmm 为 0.6875，regin/xmm 为 0.6228，regboth/xmm 为 0.3807。四槽下为 1.0013、0.8126、0.7295。后两种改变了指令数量与地址，只作探索。

第二轮 192 条。给两种搬运各补一条不同长度的 NOP，令调用点、返回点和函数入口一致。两个可执行文件中互换 gpr 和 xmm 的位置，比较同一地址、同核、同轮。实测两组 call 位于 0x401864 和 0x401c64，分别调用 0x401900 和 0x401d00。

|gpr/xmm|单槽|胜次|四槽|胜次|
|---|---:|---:|---:|---:|
|位置 0|0.7098|24/24|0.9897|14/24|
|位置 1|0.7018|24/24|0.9873|14/24|

地址互换后仍有单槽差异，四槽差距接近零。支持同槽写后读依赖对传值路径敏感。改变槽位也改变内存依赖距离，无法细分存储转发、执行端口和其他硬件因素。没有 PMU 数据。不能据此推断另一架构的绝对速度或认定某种寄存器普遍较慢。

## 复核

从仓库根对独立副本执行 v62-loop/variant.py 生成原四组，使用本目录 variant.py 生成 forced 或 scalar，均按 cargo build --release --features full --bin lua 构建并另存。run.py 后依次传入官方 lua 和 base、lazy、outline、pair、forced、scalar 的路径。CSV 保存为 time.csv。机制实验从本目录运行，使用新的临时目录 D。

```sh
cc -O2 -no-pie chain.c chain.S -o "$D/chain"
python3 chain.py "$D/chain" > "$D/chain.csv"
for k in original swap; do
  python3 swap.py "$k" > "$D/$k.S"
  cc -O2 -no-pie chain.c "$D/$k.S" -o "$D/$k"
done
python3 cross.py "$D/original" "$D/swap" > "$D/cross.csv"
python3 report.py
```

report.py 读取本目录已保存的三张原始表。未跑 Windows、PGO、其他接口模式或全套兼容测试。下一步先在发生回退的平台做同地址、同返回路径的对照，再决定是否重构。
