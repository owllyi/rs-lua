# V6.20 表写入命中与回退

基线 4c29921，Linux x86-64 Rust 1.100.1 full 普通 release，无 PGO。独立副本应用 typed.patch 后用 cargo build --offline --release --features full --bin lua 构建。对照官方 C Lua 5.5.1、V6.18 的 V6 和 V6.19 的 inline（seti）。typed 在 seti 上让动态整数命中走数组，短串命中用 findshort，写入复用含屏障的函数。未命中交还 probe_set，不建议合入。

## 结果

|同字节码动态指令|C|V6|typed|
|---|---:|---:|---:|
|SETI|47|140|66|
|SETTABLE 整数 1|54|139|101|
|SETTABLE 整数 0|87|207|229|
|SETFIELD|73|210|107|
|GETI|36|61|62|
|GETFIELD|59|94|93|

零键属于哈希部分。zero.csv 中 write_slot、main 和 raw_equal 合计保持 105 条，未观察到两次完整哈希查找。新增 22 条全部位于 VM 内，显式栈寻址由 23 增至 38。对照 C ltable.h 的 luaH_fastseti，数组范围外直接交给 luaH_psetint。候选先试数组再回通用入口，整型信息没有沿用到哈希侧。短串未命中也存在再次查找的风险，尚未量化。

36 项各两批五轮，四端 1440 条校验通过。report.csv 的 extended 按组等权（24 项核心及 8 个库，另 4 项压力单报）。V6、seti、typed 对 C 分别为 1.322、1.336、1.334。typed 直接配对 V6 的两批为 0.983、1.038，方向不稳。单布局，部分采样与绑定其他核的指令采集重叠，不能断定整体回退或提速。

每个业务三组 Callgrind 差分中位数，typed 相对 V6 的指令变化为战斗 -9.88%、订单 -1.73%、热点 +0.20%、行为 +1.69%。战斗耗时对 C 从 1.986 到 1.957，热点从 1.287 到 1.495。独立进程哈希种子未固定，指令和时间分别采样。

热点脚本只改变键范围，双方均加同一条加法，检查输出一致。0–4 时 typed 对 V6 耗时增加 13.92%，1–5 时增加 2.68%。平移也影响读取和表布局，不能将全部变化归于零键写入。下一步应让整数数组与整数哈希共享一次分流，保留元方法和屏障，分别复测两种键域及全套。

## 复现

- 四端以 -E 执行 keys.lua、../v619/edge.lua、官方 nextvar.lua 均通过。
- 用 python3 分别调用 ../v618/trace.py、../v619/dynamic.py 和 zero.py，参数为 luac C V6 typed 的路径。CSV 的 patch 指 typed。
- 以独立 lua-suite 的 run.py 执行 full --cpus 2,3 --rounds 5 --ms 8 --pack PACK --extra --stress C=C路径 V6=V6路径 seti=seti路径 typed=typed路径。report.py full 默认以 C 为参考，另加 --reference V6 得到 paired.csv。文件摘要见 full/meta.json。
- business.py 和 shift.py 的参数依次为套件 cases.lua、C、V6、typed。前者标准输出保存为 business.csv。summarize.py 输出 C、V6、typed 中位数及 typed 对 V6 变化百分比。shift 的指令仅一次差分，时间为 13 轮。
