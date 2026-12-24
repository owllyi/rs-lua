# V6.9 内建调用保护的成本

基线 789d0cd，Linux x86-64 普通 release full，无 PGO。仅实验链接，无运行时变更。结论是内建调用保护开销真实存在，但不足以解释综合差距。暂不合入。所有指令数均为 Callgrind 模拟动态指令。

在同一二进制里按环境变量选择直达返回状态的 Rust 入口或原保护调用。只识别指定内建函数地址，保留 Lua 帧、hook、导出的函数指针和未选回调的原保护。两路均有探针分支，差值包含绕开 C 包装的收益。不能据此删除通用保护。仅供离线受控输入使用，未证明任意重入、OOM、外部模块和跨平台安全性。edges.lua 在 C 及两种探针的两种模式通过。

## 结果

固定 CPU 2，按轮随机交错。guard 与 repeat 是同一保护模式。中位比值逐轮独立计算。区间为配对比值中位数按轮重采样 5000 次的 95% 区间，仅供本机探索，未校正多重比较。

|探针与用例|保护/C|直达/C|直达/保护|区间|
|---|---:|---:|---:|---:|
|type 与 abs 探针，abs|2.24|1.84|0.779|0.759–0.821|
|同上，type|2.35|1.91|0.822|0.796–0.851|
|同上，AST|2.06|1.88|0.940|0.911–0.968|
|迭代器探针，战斗|2.11|1.99|0.941|0.875–0.969|
|同上，空间查询|1.64|1.59|0.956|0.916–1.004|
|同上，事件|1.46|1.45|0.966|0.905–1.011|
|同上，寻路|1.82|1.80|0.967|0.897–1.046|

第一组 20 轮，第二组 32 轮，共 1168 条。第一组无命中的深度递归对照也慢 5.2%，指令几乎不变。第二组对象池和行为对照分别慢 4.2% 和 3.6%，区间跨 1。不可将小幅变化视作稳定的通用收益。

官方 Lua 5.5.1 调用钩子统计 main 5a6f6dc 的 28 个非第三方用例，种子 17，仅当前线程，不含协程内部。type 和 abs 仅命中 AST 和寻路。战斗每轮调用迭代器 4128 次。迭代器探针仅改变 ipairsaux。

战斗用例每次 C 356 万、保护 735 万、直达 706 万条。差分约 29.36 万，折合每次迭代器调用约 71 条，只消除对 C 指令差的 7.8%。combat.txt 总数用 11 与 1 次相减再除以 10，函数自身计数来自长样本，含预热。内联使函数边界不可直接比较。

下一步固定相同对象和更新次数，交叉比较数字循环与迭代器、局部值与表字段。对照 src/core/lvm/runtime/execute.rs:600 的 TFORCALL 和官方 lvm.c，分别量化帧准备、返回与字段访问。若无迭代器时仍有主要差距，优先查字段和分派。禁止将这个探针作为生产路径。

## 复现

仓库根目录执行。C 和 SUITE 分别为官方解释器和 cases.lua 的绝对路径，需 Valgrind。输出会覆盖本目录数据。

```bash
set -e
p=$(mktemp -d)
export CARGO_TARGET_DIR="$p/build"
q=docs/base/v69
sed 's/base_type/base_ipairsaux/g; /math_abs.*direct/d' "$q/route.c" > "$p/iter.c"
cp "$q/route.c" "$p/probe.c"
for x in probe iter; do
  gcc -Wall -Werror -O2 -Isrc/c_api/include -c "$p/$x.c" -o "$p/$x.o"
  cargo rustc --locked --offline --release --features full --bin lua -- -C link-arg="$p/$x.o" -C link-arg=-Wl,--wrap=rs_invoke_c
  cp "${CARGO_TARGET_DIR:-target}/release/lua" "$p/$x"
  for m in 0 1; do PROBE_DIRECT=$m "$p/$x" -E "$q/edges.lua"; done
done
cd "$q"
"$C" -E coverage.lua "$SUITE" >coverage.csv
taskset -c 2 python3 run.py "$C" "$p/probe"
taskset -c 2 python3 suite.py "$C" "$p/iter" "$SUITE"
python3 combat.py "$C" "$p/iter" "$SUITE" >combat.txt
python3 summary.py time.csv
python3 summary.py suite.csv
```

汇总顺序为保护/C、直达/C、直达/保护、区间下界和上界、重复/保护、直达/重复。
