# V6.2 首轮归因与下一次设计判断

研究起点为 610cd02，运行时代码为 a04c520。没有改变正式 VM。使用与 ../v61-boundary-results/hashes.txt 中一致的普通 full 产物，跳过 PGO。candidate 与 repeat 为同一 V6.1，base 为 613r，c 为官方 5.5.1 matrix。Linux CPU 2，进程内 CPU 时间为主，启动至退出墙钟另记。比较用同轮比值的中位数。

## 结果

- 增量 GC 两批对 613r 为 0.943、0.955，对 C 为 1.244、1.187。上轮回退没有复现。同一二进制的 candidate/repeat 为 0.968、0.946，当前不认定 GC 有稳定提速，也不认定有确定回退。
- 协程对 613r 为 0.583、0.602，对 C 为 1.092、1.219。收益再次出现，未连续达到 1.10。
- json.lua 原管线对 C 为 1.833、1.726。移除协程、将累加放进生产循环，两批与 C 的时间差分别缩小 1.61 ms 和扩大 2.83 ms。没有稳定方向。
- 将 96 条输入记录提前解码，保留字段校验、聚合、排序和最终编解码。json.lua 首轮 24 对差距均缩小，但 A/A 噪声较高。另用 6211、6212 两批确认，每轮各角色取三个子轮中位数。以原版减预解码版，再以 Rust 减 C，25 次 work 的净差为 17.21 和 17.35 ms。按轮重抽样一万次的 95% 区间分别为 15.70–21.70 和 16.07–19.26 ms，超过同构建对照最大绝对差 14.36 和 5.75 ms。两批各 12 轮方向一致。预解码同时改变分配、GC、查表与函数调用，不能把全部时间记给单个函数。该实验不建议实际缓存业务数据。
- dkjson、lunajson 初测也表现出解码相关差距。四个编解码器共享同一管线，只构成一个负载家族。不同库输出的 277950 与 277950.0 逐库核对，不能将数值显示差异误判为计算失败。

## 指令与设计

Valgrind Callgrind 以 5 次减 1 次再除 4，随后用原管线减预解码版。json.lua 每次 work 的新增动态指令约为 Rust 1641 万、C 881 万。递归层 luaV_execute'2 的独占差额约 425 万，约占总增量差额的 56%。机器码内联和符号边界不同，解释器独占项包含操作码主体，不能把它全部归为分派，也不能当作 CPU 时间占比。计数与计时独立。

下一阶段按一个执行链设计对照。从 src/core/ltm.rs 的 luaV_finishget 到 ldo::resolve_other 和 poscall，再到 src/libs/lstrlib.rs 的 Op::text、integer、optional 和 interval。固定输入与返回，交叉比较方法调用与本地绑定、纯 Lua 等价调用与字符串库、固定对象与新分配。先用非 JSON 文本扫描和纯表任务作独立对照。若方法绑定仅消除查表成本，就不删保护层。若参数转换占主要成本，评估一次读取参数和集中检查，保留类型转换、错误索引与重入安全。若分配占主导，改用固定分配计数重新评估 GC。未得到二类独立业务和可省时间证据前，不扩大生产重构。

## 复核

从仓库根目录执行以下两条命令即可离线复算。报告的 >5%slower 是候选比 613r 慢超过 5% 的轮数。gap_ms 为候选减 C 的配对时间差。

    python3 tools/v62_report.py <docs/base/v62-cost/samples.csv
    python3 tools/v62_summary.py docs/base/v62-cost

重新采集需已核验的本地 LuaRocks 测试包、三个可执行文件的绝对路径及可用 CPU。下列命令按顺序独立执行，VG_ROOT 指向 Valgrind 安装目录。仅使用可信的本地测试脚本和模块。

    python3 tools/v62_cost.py "$PACK" "$CPU" "$C" "$BASE" "$CANDIDATE" >samples.csv
    python3 tools/v62_ir.py "$PACK" "$C" "$CANDIDATE" >ir.csv
    python3 tools/v62_confirm.py "$PACK" "$CPU" "$C" "$CANDIDATE" >confirm.csv
