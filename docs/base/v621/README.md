# V6.21 表内核与 table 标准库对照审查

范围为 research/v65-fusion 的 c099825 和官方 Lua 5.5.1。V6.19、V6.20 是隔离补丁，未计入运行时。main 的三个对应文件有差异，结论不外推到 main。下文行号为该版本源码。审查区分接口覆盖、可观察行为和实现路径。

## 底层路径

|主题|官方 C|Rust|判断|
|---|---|---|---|
|表和节点|lobject.h 752、777|src/core/ltable.rs 19、79|字段组织相近。C 使用联合体，Rust 使用独立字段。不能据此推断私有 ABI 等价|
|数组寻址|ltable.h 108–116|ltable.rs 225–262|两者均分离值和标签。C 指针位于长度提示处，值向前减、标签向后加。Rust 指向值区起点，按容量求提示和标签地址。地址计算不同，实际指令代价需另测|
|哈希链|ltable.c 300、876、937|ltable.rs 314、473–495|C 用相对位移，Rust 用绝对下标加一，均保留冲突链及搬迁|
|容量选择与扩容|ltable.c 435–465、715、761–791|ltable.rs 645–731|数组空间判断都用三倍阈值，删除后预留约四分之一哈希空间。Rust 分阶段分配和迁移，失败回滚路径需单测|
|查找|ltable.c 958–984、lvm.c 1331|ltable.rs 349、541、1162，src/core/ltm.rs 131–150|整数取模及短串、整数分派有对应机制|
|遍历和长度|ltable.c 361、1301|ltable.rs 895–1015|都有删除后续遍历、长度提示和边界搜索。含洞表的边界和遍历顺序不应当作跨实现固定契约|
|写入|lvm.c 1368–1414、ltable.h 57–65、ltable.c 1076–1153|src/core/lvm/runtime/execute.rs 328–345，ltable.rs 579、767|C 按字节码和键类型分流，数组外进入整数哈希。V6 四条指令合流，构造通用键并查槽|
|未完成写入|lvm.c 330–345、ltable.c 1153 起|ltable.rs 94–105，ltm.rs 214–267，src/core/lapi.rs 179–211|C 的 hres 可传递空槽位置。V6 的 probe_set 返回布尔值，finish_set 无槽位参数。无元方法时走 api_raw_put，有再次定位的可能。不能把所有 miss 都算成两次哈希|
|屏障|lvm.c 1368–1414、lvm.h 的 luaV_finishfastset|ltable.rs 796–816|Rust 在存储函数中调用 remember_write。不能因执行位置不同直接删除|

## 标准库逐项映射

文件为 ltablib.c 和 src/libs/ltablib.rs。C 412–427 与 Rust 404–463 注册同一组名称。C checktab 47 与 Rust check_table 69 都针对读、写、长度检查代理对象。

|API|C 行|Rust 行|对照重点|
|---|---:|---:|---|
|create|64|103|序列与哈希预分配，Rust 提前检查哈希溢出|
|insert|74|122|从尾部向后移，支持指定位置|
|remove|104|146|保留移出值、前移、尾部清空|
|move|128|163|范围和溢出检查、目标相等判断、重叠逆序复制|
|concat|169|245|先取长度，处理分隔符、逐项转换，Rust 使用内部 Buffer|
|pack|194|193|反向入表并记录 n，保留 nil 参数数目|
|unpack|207|218|检查栈与结果数，Rust 使用 abs_diff 及闭区间|
|sort|397、344|388、333|分区快排、优先递归较小区间。失衡时 C 用 luaL_makeseed，Rust 用 RandomState 哈希区间，比较调用序列不保证逐次相同|

重点在共享读写入口。C 的 lua_geti、lua_seti 位于 lapi.c 727、908。Rust 的 get、put 在 ltablib.rs 91–101，走 luaV_get、luaV_set。后者经 ltm.rs 224 的 probe_set。仅修改 execute.rs 的操作码处理无法覆盖库内所有写入。优先统一整数数组、整数哈希、短串命中及未命中协议，再判断是否需要单独改库算法。跨元方法、GC、扩容后禁止继续使用旧槽位。

## 复核

使用 V6.20 full/meta.json 的 C 和 V6 对应二进制，Linux full。两端分别执行 -E audit.lua，42 行标准输出一致，见 expected.txt。包括 8 个名称、参数错误、代理事件顺序、重叠复制、nil 和溢出。官方 5.5.1 测试目录下的 nextvar.lua 和 sort.lua 均以 -E 单独执行，四次退出码均为零且打印 OK。未加载内部 T 模块，未覆盖分配失败、大规模随机排序的所有比较轨迹或 Windows。本轮没有新增性能测量。
