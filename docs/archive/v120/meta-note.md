# V12 实验包说明

基点 ac707d4，Linux x86-64，Rust 1.100.1，锁定依赖，普通 Full Release，无 JIT 或 PGO。原始数据为本轮计时。负值代表耗时下降，均为相对时间。独立进程在启动、装载、预热与 GC 后由父进程读取子进程 CPU 时钟，另存实际经过时间。meta.json 只沿用先前四方实验的用例、库和循环校准信息，本轮二进制以 SHA256SUMS 为准。

每个测试按逻辑 CPU 2、3 分批，批内按每个用例生成独立 Williams 平衡方阵。机制实验为四批，交付实验为每布局两批。suite、field、rev 各自对当轮同布局 base 比较，后缀 17、83 为链接器 .text.* 重排种子。单进程测试较短，本云主机单轮波动明显。对同轮两份候选与两份基线分别取几何均值再配对，逐用例取对数比中位数，组内等权几何平均。跨布局等权只用于筛选。robust.csv 给出单基线、对数均值、重复角色等敏感性，不能把不同组的中位比直接相除。ip5 为 combat、events、path、spatial、scheduler，field3 为 combat、pool、objects。

## 重算

使用 Python 3。执行 python3 validate.py isw tsw suite suite17 suite83 field field17 field83 float rev rev17 rev83 核验平衡、行数与输出一致性。将 validate.py 换为 stats.py 生成各项汇总，再执行 python3 report.py 与 python3 robustness.py。重跑解释器须另备外部库包，将环境变量 A 指向有 pack 目录的测试依赖根目录，按 bench.py、run.py 解析。独立新目录运行，避免覆盖旧记录。

## 构建和角色

所有 rs-lua 补丁均独立基于 ac707d4，逐个建工作树，以 git apply 应用单个补丁。正式对照用 layout 和 cc 脚本中 cargo rustc 命令，切换工作树名及 D 路径。默认布局仍由相同链接器构建，未使用历史 rs 二进制。bin/C 是官方 Lua 5.5.1。bin/isw、tsw、diag、hits 使用 cargo build --locked --release --no-default-features --features full --bin lua。机制版 MODE 0 回原路，1 直接求值后装帧并提交，2 直接求值免帧。它们共享函数身份、参数及安全条件检查，因此 0 也有探测成本。1 的求值发生在装帧前，和生产调用协议不同。t 未增加静态串缓存，保留短串哈希查找和复活。ri、rt 将身份判断移入 resolve_other，在保留 reserve 和 successor 后尝试，符合条件的显式调用也可命中。f 只存 256 个线程局部槽位号，命中仍检查当前表和键，首次插入可能多查一次。nodes.csv 是按 PC 记录上个成功整数写位置的理想化计数，包含脚本初始化。counts.csv 是独立组合诊断程序七次执行减零次，未用作计时。

perf.py 对应 isw、tsw 和 suite 系列。more.py 对应 field 系列及外部 omniLua，revision.py 对应 rev 系列。float.patch 仅用于 ianm199/omnilua d3903c3 的独立研究副本，以 cargo build --release --locked -p omnilua-cli 编译。所有组去掉静态浮点改写，调用点按 MODE 0/1/2/3 选择不尝试、仅 ADD、仅 MULK 或两者；不启用 SUB 和 MUL 改写。补充 extra 浮点循环由 more.py 生成。保留同一二进制的掩码判断。未包含第三方仓库、依赖包或二进制。所有补丁均为研究原型。
## 研究限制

- i 和 t 直接在指令分派处检查。ri 和 rt 是第二次、最后一次实现调整，统一放到已有的宿主函数进入点。除入口位置外还改变了预留栈、获取后继帧等工作是否执行，不能把版本差异全部归因于代码布局。
- 原版模式 0 已经增加了候选入口的守卫。模式 1 在建帧前求值并跳过通用注册表和函数体，模式 2 还省去结果压栈与 poscall。1/0 不是纯字符串优化，2/1 也包含提交成本。
- 对比有效性主要看独立构建、不同布局的方向与重复对照。每布局只有两批，重排并非独立机器。若重复偏差接近作用幅度，不据此认定生产可交付收益。
- 研究未执行完整官方套件、ABI、多平台和故障注入。既有 reader_handler.lua 失败未重新评估。脚本 edge.lua 测试 C 边界拒绝挂起和普通循环体允许挂起。extra.lua 测试重哈希、元方法、类型重绑定、GC 和字节码往返。原型未通过发布审查。

confirm 和 holdout 是 T 默认布局的事后加长复核，分别 8 和 4 项，均为同批 4 角色、6 批合计 24 轮，循环次数为旧校准的 2.5 倍。holdout 的四个用例由已观察到的跨布局变化选取，不是盲测留出集。重算请在上述 validate.py 和 stats.py 的参数末尾加 confirm holdout。checkall.py 根据不同输入和 reps 另外用官方 C 核验结果。数据只允许比较同批角色。
