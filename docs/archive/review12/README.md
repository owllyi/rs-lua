# V12 补充复核

在当前目录执行 python3 check.py 即可从 switch.csv 及 counters.csv 重建两张表。无新测速。switch.csv 来自 deep，counters.csv 来自 V12 初始设计包。两者不是同次运行。

- sensitivity.csv 是 omniLua 实验版相对本身基线的耗时变化百分比。median_on 和 median_repeat 各用一个对照，median_double 以同轮两对照几何均值为分母，geomean_double 是所有轮次相同比值的几何均值。最后四列按批次计算双对照对数比中位数。每批 8 轮，只有两个逻辑 CPU。不能反推 rs-lua 加速比例。
- coverage.csv 为历史 rs-lua 诊断计数的 trial 0。TFORCALL 含其他迭代器，不能当成内建 ipairs 命中数。ShortUpdate 含非 SETFIELD 写入。LuaFrame 包含其他入口，不能直接当作固定参数命中数。次数不等于时间。
- 例如 churn 的 SETFIELD 为 28672，ShortUpdate 为 0，适合发现未命中代价。orders 的 SETFIELD 为 0，SETTABLE 为 13713，适合检查通用整数写入是否受到影响。objects、pool 和 combat 可用于检查已有短键覆盖。
paired.py 从 Step 8 的 main、focus、hits 及 coverage.csv 重算 iterator.csv。三列分别为 noI 相对两份基线几何平均及两个单基线的比值，1 以上表示关闭后变慢。hit 和 miss 依照计数版 ip_hits 分组。
