# V6.7 数组写入成本拆分

只在一次性副本实验。基线 b42d675，官方 C Lua 5.5.1、Linux x86-64、Rust 1.100.1、普通 release full，仅构建 rlib 和 CLI。沿用 [V6.6](../v66/README.md) 的 late 版本，将保护推迟到首次写入未命中。所有新变体从同一 late 源码独立生成。

- inline 仅强制内联 luaH_pset，通用键规范化和 write_slot 不变。
- array 模仿 C ltable.h 第 57 行，整数且在数组容量内先检查已有槽或缺少 __newindex，再调用原 write_array。其他键回到通用逻辑。generic_set 固定不内联。
- fused 在 array 上只加一处 write_array 强制内联。三者保留写屏障。array_index 排除负数、零和非整数标签，整数值的浮点键仍经通用规范化。

## 计量方式

复用 v66/probe.lua，算术与写入用相同循环，每进程跑两次。每个模式先取 25000 与 5000 次的 Callgrind Ir 差，除以 40000，再减算术对照。counts.csv 记录原值，summary.csv 按函数排除子调用后归类。已内联指令计入调用者。负键是哈希对照。测到的是整个循环净变化，不代表每个函数的源码开销，也不能据此推断 CPU 周期。结果校验按模式与次数分组，键偏移不改变校验值。

|模式|正整数数组写入净增 Ir|负整数哈希写入净增 Ir|
|---|---:|---:|
|官方 C|54|86|
|V6|228|302|
|late|162|234|
|inline|139|211|
|array|121|242|
|fused|95|240|

late 正整数增量中，执行器自身约 81，luaH_pset 48，write_slot 33。只内联通用写入，执行器自身增至 106，槽查找仍为 33，净省 23。array 跳过槽查找，执行器承担 95，单独 write_array 承担 26。fused 让写入也进入调用端，执行器净变化仍约 95，独立调用消失。不能把 26 全算成 call 指令成本，内联也改变值传递和优化机会。负键的通用查找仍需约 65，array 和 fused 多了一次分流。符号位置与大小见 symbols.txt。没有依据将剩余 41 条一律归于 Rust 安全检查。

## 复现

在研究分支根目录，使用独立干净副本 COPY。仅将 crate-type 改为 ["rlib"]，对每个变体在同一个构建目录按以下顺序生成产物，另存可执行文件后清理构建缓存。第一步的基础变化只需应用一次，第二个生成器每次从原始 src/core/ltable.rs 开始。

```sh
q=docs/base/v67
python3 docs/base/v66/variant.py COPY
rustfmt --edition 2024 COPY/src/core/ltm.rs
python3 "$q/variant.py" COPY array
cargo build --manifest-path COPY/Cargo.toml --offline --release --features full --bin lua
python3 "$q/measure.py" C V6 LATE ARRAY INLINE FUSED > "$q/counts.csv"
python3 "$q/report.py" > "$q/summary.csv"
```

测量脚本依赖 Valgrind 3.24 和 callgrind_annotate。另将 S 指向 main 5a6f6dc 的 benchmarks/lua-suite，PACK 指向可信八库目录。下列命令用实际程序路径替代大写占位符。三个批次独立比较，不横向相除。用 report.py 默认参数及 --reference V6 分别生成对 C 和同轮 V6 的比值。各组完整性由报告程序检查。

```sh
python3 "$S/run.py" full-new --cpus 2,3 --rounds 10 --ms 12 --pack PACK --extra --stress C=C V6=V6 array=ARRAY inline=INLINE repeat=V6
python3 "$q/focus.py" "$S" focus-new --cpus 2,3 --rounds 10 --ms 18 C=C V6=V6 array=ARRAY inline=INLINE fused=FUSED repeat=V6
python3 "$S/run.py" confirm-new --cpus 2,3 --rounds 10 --ms 15 --pack PACK --extra --stress C=C V6=V6 fused=FUSED repeat=V6
```

三个候选均与 C 对照通过本目录 edge.lua、v66/edge.lua、tests 下 table_borders、table_writes、table_reserve、vm_tables、dispatch_edges。覆盖已有键、空洞、整数浮点键、元方法挂起、两种 GC 及写入错误。未做官方全套、三种接口、Windows 与 PGO 验证。首组全量计时有部分时间与绑定 CPU 0 的编译及计数任务重叠，单项小差距需要复验。后续两组独立运行。

## 业务验证与决策

首组全量 3600 条，V6、array、inline 的扩展成绩各为 C 的 1.351、1.336、1.319 倍。相对同轮 V6 的配对几何均值分别为 1、0.987、0.976。独立九项 1080 条，array、inline、fused 相对 V6 为 0.979、0.948、0.980。矩阵计算三者分别为 1.025、0.913、0.995，未复现上次两位数回退。inline 不是无代价的，首组 packet、motion 和复测 combat 两批均慢超过 5%。compare.py 仅筛查两批超过 5% 且超过同程序偏差的信号，不能代替显著性检验。

fused 全量确认 2880 条，V6/C 为 1.360，fused/C 为 1.389。直接配对 fused/V6 两批 1.032、1.007，合并 1.015，重复 V6/V6 为 1.007。motion 两批慢 17.0%、17.6%，join 慢 6.0%、7.5%。矩阵计算在这组为 C 的 1.489，V6 为 1.328、重复 V6 为 1.417，应视为不稳定。三场合计 7560 条输出一致。

结论是数组命中先走通用查找、分离的写入调用与保护边界共同放大指令数。相对 C 的净差距由约 174 降至 41，但数值更低不保证产品更快。不合入。下一步以 inline 为对照，固定调用约定、改变链接布局，优先排查不依赖表写入的 motion 回退，结合执行器反汇编区分寄存器搬移与代码布局。未取得硬件计数器证据，不能直接断言缓存或预测为原因。
