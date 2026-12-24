# V6.22 单独对齐数组布局

基线 d23b448，Linux x86-64，Rust 1.100.1 release full，无 PGO。独立副本只改 src/core/ltable.rs，未叠加 V6.19 或 V6.20。对照 Lua 5.5.1 ltable.h 108–116，array 指向长度提示，值位于负向 i+1，标签从提示后正向索引。扩容把旧值区复制到新值区尾端，释放前减去原容量还原分配地址。未更改写入分派、扩容策略及屏障。

## 实测

|动态指令|官方 C|V6|反向|
|---|---:|---:|---:|
|GETI|36|61|65|
|GETTABLE 整数|43|63|67|
|SETI|47|140|135|
|SETTABLE 整数|54|139|135|
|GETFIELD|59|94|92|
|SETFIELD|73|210|207|

两条读取的显式栈访问均从 4 增至 8，跳转加 1，剩余类别净减 1。SETI 的 write_slot 保持 33，VM 自耗从 107 到 102。未访问数组的字段操作也有变化，表明布局改动伴随其他机器码变化。不能将全部变化归因于寻址方向或缓存。

|顺序循环，反向耗时 / V6，逐轮比值中位数|CPU 2|CPU 3|
|---|---:|---:|
|读 16|1.166|1.145|
|读 1024|1.138|1.209|
|读 65536|1.178|1.152|
|写 16|1.052|0.972|
|写 1024|1.003|1.053|
|写 65536|0.943|1.022|

两个 CPU 各 11 轮，三端共 396 条记录。读包含累加，写包含循环，计时外验证结果。仅各一个二进制布局。结论限于当前构建。反向布局没有解决写入差距，读循环稳定变慢。保留原布局。下一步优先测整数哈希入口与未完成写入的槽位传递，避免为验证该假设同时改布局。

## 验证与复现

- 在基线副本应用 reverse.patch，cargo build --offline --release --features full --bin lua。原 V6 及官方 C 使用 V6.20 full/meta.json 的 V6、C。
- python3 trace.py luac C V6 reverse 以官方字节码作 Callgrind 地址差分，输出 dynamic.csv。解释器名称换成路径。
- 在本目录及 repeat 分别用 taskset -c 2 和 taskset -c 3 执行 python3 sweep.py C V6 reverse，从各目录运行 summarize.py。输出为三端 ns 中位数、配对比值及候选胜出次数。
- 候选通过官方 nextvar.lua、sort.lua，V6.19 edge.lua、V6.20 keys.lua、V6.21 audit.lua 输出核对。resize.lua 三端通过，覆盖两种 GC 和九个预分配容量。
- 系统加载器缺少调试符号，改用已有的匹配 glibc 加载器及其调试符号。Memcheck 对候选执行 resize.lua 报告 0 错误，确定、间接、可能泄漏均为零，仍可达 642 字节。只覆盖本用例，未执行全套或 Windows。
