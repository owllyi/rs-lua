# V6.23 整数哈希覆盖与首次插入

在 12c95e8 的隔离副本依次应用 ../v620/typed.patch 与 int.patch。Rust 1.100.1 Linux x86-64 full release，无 PGO。typed 是 V6.20，int 仅调整其 set_existing 整数分支。按 Lua 5.5.1 ltable.h 的 luaH_fastseti 区分数组和哈希命中，复用 findint 和带屏障的 write_node。只针对动态键，未改 SETI。没找到活节点时仍走原回退。

## 发现

|指标|官方 C|V6|typed|int|
|---|---:|---:|---:|---:|
|动态零键覆盖 Ir，扣除循环|87|207|229|112|
|零键 ns，含循环|9.68|20.46|23.60|13.88|
|负一键 ns|10.58|25.25|28.92|15.61|
|连续新负键 ns，含扩容|62.47|94.92|96.40|101.71|
|热点 0–4 脚本 μs|438|611|627|603|
|热点 1–5 脚本 μs|473|522|595|567|
|套件 hot 对 C 耗时|1|1.286|1.544|1.370|
|套件 extended 对 C 耗时|1|1.329|1.348|1.342|

零键覆盖省下的 95 条可直接核算。V6 的 write_slot、main、raw_equal 分别为 65、21、19 条，候选不再调用这三个函数，VM 自耗从 102 增至 112。候选与 typed 对照的 229 来自 V6.20 zero.csv。覆盖收益没有稳定转化为整套收益。int / V6 直接配对两批为 0.982、1.023，总计 1.005。extended 按组等权，压力项另报。热点专项含平移和加权校验，不等同于套件 hot。

预分配 table.create(0,8192)，写入 100 与 5100 个不同负整数键。三端 Rust 的 write_slot 调用都从 433 增到 10434，差 10001。每次新增约两次通用查槽。每次新增的差分 Ir 分别为 V6 681、typed 716、int 743。独立进程包含启动噪声，内联 findint 不计为独立调用。

源码路径为 src/core/ltm.rs 214 的 probe_set 调用 ltable.rs 579 的 luaH_pset，第一次查槽。未命中且无元方法时经 ltm.rs 240 的 finish_set、lapi.rs 179 的 api_raw_put、ltable/runtime.rs 120 的 assign，再由 ltable.rs 834 的 assign 第二次查槽。候选还在此前探测整数节点。这解释了覆盖与插入的成本差异，不能解释全部业务差距。

下一步单独验证未命中状态传递。仅在同一表、键不变、未跨回调或扩容时消费已知缺失状态。删除槽、键规范化、元方法转发及 GC 需分别处理。原始写入 API 保留完整定位。暂不合入。

## 复核

- cargo build --offline --release --features full --bin lua。候选通过官方 nextvar.lua、sort.lua，本目录 edge.lua 及 V6.19 至 V6.22 的 edge、keys、audit（比对 expected.txt）、resize。
- python3 ../v620/zero.py luac C V6 int 生成 zero.csv，patch 为 int。python3 probe.py C V6 typed int 生成 samples.csv，summary.py 汇总，时间为 15 轮中位数，Ir 含循环。python3 miss.py V6 typed int 输出 miss.txt。
- V6.20 套件命令使用 C、V6、typed、int 四端，36 项两批各 5 轮，1440 条校验通过。报告以文件名指定参考端。单构建，部分轮次与绑定其他核的 Callgrind 重叠。没有 Windows 或全模式验证。
