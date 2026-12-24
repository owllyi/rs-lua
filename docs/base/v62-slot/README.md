# V6.2 浮点循环原槽更新与返回值

研究分支 9ca4444，Linux x86-64 Xeon 8573C，Rust 1.100.1，普通 release full，未使用 PGO。沿用上轮官方 Lua 5.5.1、base、lazy、pair 二进制，见 hashes.txt。仅在隔离副本生成变体。

## 对照与保护

C 的 lvm.c 第 273–286 行 floatforloop 接收栈位置，按步长方向比较，仅在继续时回写索引。Rust 原函数在 src/core/lvm/runtime/numeric.rs 按值接收三个 TValue，返回 Result<Option<TValue>, ForError>。以延迟读取的 lazy 为起点，pair 禁止内联原函数，另测以下实现。

- index 仅用可变引用传递索引，原地写入，返回 Result<bool, ForError>。
- window 传入连续三个槽，仍返回相同 Result。
- compact 与 window 的差别是改用 Option<bool> 表达继续、结束、无效，在调用处恢复原错误。
- inlined 强制内联 window，其余三种禁止内联。

src/core/lvm/validate.rs 第 217 行要求 a+2 在帧内。实验依赖已初始化且连续的栈、调用期间独占三个槽和指针有效，函数不分配、不重入，借用在跳转或处理错误前结束。保留三项类型检查。edge.lua 对照正负步长和 hook 触发，另在 Rust 单独检查调试篡改三个控制槽的错误。此验证不构成对所有栈别名情形的证明。

## 机器码证据

见 asm.txt 与 calls.txt。window 函数 93 字节，调用点 bb489 将栈上结果地址传入 rdi，返回后读取两个字段。compact 函数 83 字节，用 al 返回，省去该结果区。二者均生成直接写索引的 movsd，调用前仍有四次寄存器搬移，调用后仍有栈重载。字节数不等于动态指令数。这些结论仅针对所测二进制。

## 测量

CPU 2、3 各十轮，打乱用例和宿主顺序，每次核对输出，共 800 条。按同核同轮耗时比取中位数。float 累加，move 仅保存当前循环值，后者减少了累加依赖。两个用例迭代次数不同，仅在各自用例内部比较。

|相对 base|float|move|p01|p06|xor|
|---|---:|---:|---:|---:|---:|
|pair|1.0594|1.0137|0.9299|0.9127|0.8886|
|index|0.9712|0.9397|0.9274|0.8900|0.8618|
|window|0.9929|0.9391|0.9811|0.9261|0.9595|
|inlined|1.0055|0.9196|1.0166|1.0250|1.0580|
|compact|1.0340|1.0059|1.0284|0.9681|0.9930|

index 相对 pair 的 float 和 move 为 0.9238、0.9350，均胜 17/20。相对 base 的 float 只胜 11/20。index 相对 C 依次为 1.4301、1.2900、1.2025、1.2806、1.3457。均未达 1.10。四个实验宿主各通过 17 项 interrupt.py 场景。

compact 相对 window 浮点累加慢 5.95%，move 慢 7.11%，纯整数 xor 也慢 4.72%。xor 不走浮点函数，因此不能把差异全归给函数内部。可以排除仅消除返回区就足以提速的判断。候选保留 index 供研究，下一步固定调用端机器码、分别替换相同签名的函数体，再做不同链接布局的交叉对照。未测 Windows 新变体、硬件事件、完整兼容套件或 0.1.1 回退，不据此改生产代码。

## 复现

在仓库根目录以独立干净源码副本分别构建，各副本仅将 crate-type 设为 ["rlib"]。先用 python3 docs/base/v62-loop/variant.py COPY MODE 生成 base、lazy、pair，另四份用本目录 variant.py。每份执行 cargo build --manifest-path COPY/Cargo.toml --offline --release --features full --bin lua 并独立保存程序。Linux 允许绑定 CPU 2、3 时执行以下命令，参数为二进制路径。

```sh
q=docs/base/v62-slot
python3 "$q/run.py" LUA551 BASE LAZY PAIR INDEX WINDOW INLINED COMPACT > "$q/time.csv"
python3 "$q/report.py" > "$q/summary.csv"
python3 tests/interrupt.py INDEX WINDOW INLINED COMPACT
```
