# V6.2 独立负载验证和设计范围

## 实验口径

沿用 a04c520 普通 full Linux 二进制 3998c95e…、官方 Lua 5.5.1 d4fbd32a…，完整摘要见 ../v61-boundary-results/hashes.txt。官方 luac 生成同一份字节码，在 CPU 2 上分两批各 12 轮，轮内随机宿主和案例顺序。C、Rust 和 Rust 相同二进制重复角色运行同一顺序。脚本核对结果，os.clock 仅计循环函数，单位为每次迭代的 CPU 纳秒。每轮每个角色取子轮中位数，再比较两案例的时间差，最后减去 C 同样的差。正数表示换用前一个案例时 Rust 比 C 额外多付出的时间。

summary.txt、growth.txt、confirm.txt 列为种子、处理组、对照组、净差中位数、95% 区间上下界、同构建对照最大绝对差、正向轮数。用种子对应的随机数按轮配对重抽样一万次。要求两批区间同向不跨零且中位效应超过同批噪声。首轮和增长实验各 3 子轮，文本确认各 9 子轮。ir.csv 与 growth-ir.csv 用 Callgrind 的 8400 与 400 次全进程 Ir 做差分，仅用于解释结构，初始化、堆状态和启动波动可能残留。

## 表与分配

- 新空表逐次写两项相对重用表，首轮额外 109.88、115.62 ns。独立增长实验正常 GC 下复现 102.48、113.95 ns，停 GC 后仍有 140.67、117.64 ns。暂停只覆盖定时区，不能排除分配器和内存布局影响。
- 改用预置两个 nil 的表再做同样写入，正常 GC 下净差缩小 93.70、94.91 ns。两批均 12/12 同向，第一批没有超过最大噪声。每迭代 Rust 与 C 的 Ir 差从约 2199 缩小到 547。两种构造的 NEWTABLE 和 SETLIST 工作不同，不能把全部差额指定给一次扩容。
- 直接列表构造的 Ir 差约 162。原 gc_inc 业务使用列表构造，因此不能用空表的结果解释该业务。上一轮 json.lua 中 Table::grow 的独占增量仅约 3.56 万 Ir，无法凭此认定它是 JSON 主因。表增长列为单独问题。

## 代码核对

Lua 5.5.1 lvm.c 1434–1444 与 src/core/lvm/runtime/execute.rs 300–326 均先保存接收者并探测字段，未命中才进入 finishget。Rust 已有短字符串键探测。字符串接收者进入 src/core/ltm.rs 166–203 的 NonTable 分支，经元表委托后再查表。不能删除可变的 __index 或缓存跨回调的槽地址。

官方 lstrlib.c 85、166 行与 src/libs/lstrlib.rs 88–115、240–250 行都需要类型转换和区间处理。Rust optional 对非空参数先取值再经 integer 取值，src/core/lstate/stack.rs 15–36 也有位置检查。源码重复不等于机器指令重复。显式第三参数的首轮净差为 −0.55、0.27 ns，区间跨零，现有证据不支持优先删除这些检查。

## 离线复算

在仓库根目录执行以下命令，不需要构建或第三方模块。

    python3 tools/v62_scan_report.py <docs/base/v62-scan/time.csv
    python3 tools/v62_scan_report.py growth <docs/base/v62-scan/growth.csv
    python3 tools/v62_scan_report.py confirm <docs/base/v62-scan/confirm.csv

采集命令的最后一个参数可省略。计时支持 growth、confirm，指令计数仅支持 growth，VG_ROOT 指向 Valgrind 安装前缀。

    python3 tools/v62_scan.py 2 "$LUAC" "$C" "$RS" growth
    python3 tools/v62_scan_ir.py "$LUAC" "$C" "$RS" growth

## 文本确认与重构决策

- byte 方法调用相对本地绑定的净差为 14.75、11.80 ns，23/24 轮同向。sub 对应 10.48、11.97 ns，22/24 轮同向。byte 本地调用相对 Lua 查表函数为 21.21、22.54 ns，24/24 轮同向。最后一组同时改变函数主体和入口，不能拆解成纯 ABI 成本。三组都未连续两批超过 A/A 最大噪声。
- 方法查找附加 Ir 差约为 byte 89、sub 123。普通表命中相对本地调用仅约 3。直接命中与字符串的元表委托是两条不同路径。文本和 JSON 共同指向字符串方法链，仍缺同一程序内部保持语义的因果干预。
- 综合决策为保留 V6.1。暂不把表增长、字符串和 GC 捆绑重写。下一步使用同一程序中交替执行的配对块，固定 key、接收者和实际函数，比较短键委托二次探测、入口参数读取、结果提交。对比本地绑定与方法调用时，必须对可变元表、动态替换、函数式 __index、Hook、挂起后恢复作单独正确性对照。若确认查找是公共成本，设计从 field 到 finishget 的统一键传递，保留非短键退路和每一跳重新探测。若差距仅出现在库体，则独立评审集中参数读取，保持报错顺序及数字转换。任何方案须回测原始 JSON 和非 JSON 文本扫描，不能把微基准净差当成可兑现收益。
- 表增长后续单独比对 Lua ltable.c 715、761、918 与 src/core/ltable.rs 702、833 的分区决策、分配次数和重试。保留弱表在紧急回收后的重读、旧表失败原子性和写屏障。不得根据两元素样例添加专用分支。
