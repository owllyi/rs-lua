# V9.0 栈边界与自然容量

Linux x86-64，a770021 的运行时，Rust 1.100.1 release full，无 PGO。空间受限，在临时副本分别只生成 staticlib 和 rlib + lua。没有加入数组执行器。

## 七层 Lua → C → Lua

每轮每组 100 个新状态。每状态首次成功、超限申请被拒、叶子报错逐层退出、完整 GC 后再次成功。检查栈顶、参数、绝对索引、捕获变量和返回值。两端常规九轮各 94,500 次回调，在强制组各 6,300 次检查期间增长搬迁。分配器在释放旧块前分配并复制，每层必须观察到增长。超限与错误恢复在计时外。仅首次成功链的进程 CPU 微秒，取轮均值的中位数。

|组|官方 5.5.1|full|
|---|---:|---:|
|0 普通|11.10|13.35|
|1 先申请 65536 槽，逐层检查|9.19|64.27|
|2 自然增长，逐层申请 512 至 32768|81.64|74.24|
|3 同上，强制换址|116.74|112.70|
|4 先申请 65536 槽，不逐层检查|11.09|58.39|

另三轮仅计时段暂停 GC，full 组 1、4 降至 8.70、9.79 微秒。大栈异常与 GC 调度相关，单独检查不能解释。src/core/lgc.rs:240–251 的原子阶段缩栈和清空尾部值得核查。未拆分两者成本。预留发生在加载前，未保证一直保有容量。微秒级数据只作诊断，不建议停 GC。

## 自然覆盖与整体基线

正常 CLI 每个核心案例每端两批各五轮，目标 35 ms，CPU 1、2，480 条校验一致。每项先求各端中位数，再取耗时比的几何平均。full/C 分批 1.281、1.330，合并 1.307。没有候选加速数据。

独立插桩按相同 reps 各重放一次，重复复核计数一致。普通分派处从当前 func+1 到 stack_last 计数，排除 EXTRA_STACK。24 项各自为零命中，共 109,931,391 次，故可用段为零，段长无定义。正控 500 层递归命中 936/3013，4096 个开放结果命中 24582/32786。协程递归 5 层为 0/52，500 层为 940/3022。容量仅为上界，未证明独占。未覆盖全部微核、Windows 或候选窗口跨边界的安全性。

## 复测

在仓库根目录，C 指向官方源码构建目录，R 指向普通 full release 输出。不要定义 NDEBUG。O 指向单独复制的无 .git 源树，OUT 为新目录。

```sh
cc -O2 -I"$C" tools/v9/reentry.c "$C/liblua.a" -lm -ldl -o /tmp/v9-c
cc -O2 -Isrc/c_api/include tools/v9/reentry.c "$R/librs_lua.a" -lm -ldl -lpthread -o /tmp/v9-rs
# 分别运行两个程序，诊断组另设 V9_PAUSE_GC=1
python3 benchmarks/lua-suite/run.py "$OUT" c="$C/lua" rs="$R/lua" --rounds 5 --ms 35 --cpus 1,2
python3 tools/v9/capacity.py "$O"
(cd "$O" && cargo build --release --features full --bin lua)
python3 tools/v9/replay.py "$O/target/release/lua" "$OUT/time.csv"
```
