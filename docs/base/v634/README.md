# V6.34 C 回调结果验证的实际成本

基线 b2e04eb，Linux x86-64，Rust 1.100.1 普通 release full，无 PGO。仅在临时副本应用 host.patch。结论为不合入。

## 直接证据

- vm.txt 为 V6.33 单参探针扣空循环后的热地址，按函数和地址排序。基线 resolve_other 在 0x8d422 附近检查当前帧，通过两个栈索引计算可返回个数。随后 poscall 在 0x8e35b 再比较当前帧。见 src/core/lresume.rs 83–90、src/core/ldo.rs 460 起。第一次排除函数槽，第二次还需防止关闭或 Hook 后的范围变化，不能简单删掉后者。
- 候选只在无 Hook、无待关闭变量的连续区间复用验证结果。直接由当前 top 与函数槽的距离计算可返回个数。保留帧、来源、目标容量、可写性检查。涉及重入继续走原 poscall，C 保护不变。
- 原单参 419 条减至 400，官方约 184。resolve_other 加返回函数由 101+78 变为 85+75，含编译器改变函数边界的效果。VM 174 不变，保护包装 64 不变。减少约 19 条，消除原 235 条差距的 8%。通用迭代每项由 678 降至 659，C 为 338。基线数据见 V6.33，均为 Callgrind 指令差分。
- 官方 luac -l 核对单参含 3 条 MOVE，双参含 5 条。按 V6.32 的 MOVE 成本分摊，单参 VM 自耗扣除 MOVE 后 C 为 93−3×21=30，V6 为 174−3×29=87。双参分别为 135−5×21=30、232−5×29=87。两种签名共同的差额约 57 条，含分派。V6 返回后 0xbde00–0xbde5f 的 22 条涉及重载、帧、闭包和容量检查及控制转移，见 execute.rs 185–189、492–513 和 window.rs 46–61。这是 22 条总成本，不能视作全部可删。进程和符号差分有取整误差。

## 计时与决定

复用 V6.33 驱动，两核各十轮，720 条结果均校验。候选减基线，单位 ns，按轮扣除对照后配对。单参 +0.05，双参 +2.93，固定键迭代器 +7.19，实际通用循环 −1.70。后者同文件重复差中位数 4.39。单布局无法排除代码位置影响，未证明通用收益。停止单独改写 finish。下一方向先核算 VM 保存、重建与通用准备的共同成本，不能跨回调缓存旧栈指针。常规结果检查本身不足以解释主要差距。

候选通过项目 vm_close_boundary、vm_reentry、vm_return。c_yield_close 直接运行时基线与候选都因缺少 T 失败，按 Makefile 774–781 加载 t_userdata.c 编译的测试模块后，官方、基线和候选均通过。官方 calls、locals、coroutine、db 使用 _soft、_port、_U，未加载内部 T，包含跳过项。未测全量、其他接口或 Windows。

## 复核

在临时副本以 patch -p1 应用零上下文补丁，cargo build --offline --locked --release --features full --bin lua。独立输出目录按 V6.33 编译 probe.so，PYTHONPATH 指向 v632。run.py 的参数依次为官方 luac、官方 lua、V6-0、候选。iter.py 与设置 IR=1 的 run.py 将最后两项互换。因此 time.csv 中 B 是候选，iter.csv 中 B 是基线，两个指令 CSV 中 V6 指候选。python3 stats.py 可离线核对 stats.txt，列为用例、C、基线、候选、配对差、两核各自差、同文件波动、候选较快次数。vm.py 在本目录按普通 run.py 参数运行，需要本地 probe.so 和相邻 v632、v633，输出重定向到 vm.txt。候选 SHA-256 为 d531453f5f2983db1a9104c852fd88575131ed64d12407d09708ac8f9aa7ecc2。
