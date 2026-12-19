# LuaRocks 第三方冒烟测试

Linux x86-64，官方 Lua 5.5.1 和新版 release 实测各 36/36。31 个纯 Lua 包、5 个 C 扩展。每包一条代表性操作，具体断言在 cases，版本及源包指纹在 SHA256SUMS。按发行包计数，csv 和 lua-csv、semver 和 lua-semver 可能有共同来源。没有运行上游完整测试或安装脚本。纯 Lua 直接加载模块入口，原生扩展使用官方头编译一次，两端加载同一个 .so。

从仓库根目录执行，需 Bash、Python 3、libseccomp.so.2、cc、curl，指定官方 src 绝对路径。仅在隔离环境使用。每次测试有独立临时目录和进程，限制 4 秒、256 MiB，禁用部分 Lua 文件及命令接口，seccomp 限制新建套接字及子进程。未隔离整个文件系统。

```bash
set -e
export LUA_SRC=/absolute/path/to/lua-5.5.1/src
D="$PWD/tests/thirdparty"
candidate="$PWD/target/release/lua"
mkdir -p target/qa2
cd "$(mktemp -d target/qa2/run.XXXXXXXX)"
while read -r hash file; do
  curl -fsSL "https://luarocks.org/$file" -o "$file"
done < "$D/SHA256SUMS"
python3 "$D/prepare.py"
bash "$D/build.sh"
python3 "$D/run.py" "$LUA_SRC/lua" "$candidate"
```

额外尝试未计入通过数。tamale 1.2.2-1 第 36 行调用旧版 module，两端加载失败。LuaUnit 3.3-1 第 212 行使用 math.randomseed(os.clock()*1E11)，首次新版失败，单独重复 10000 次官方和新版分别出现 373 和 514 次非整数报错，次数随计时变化。utf8 1.3-0 源文件 lutf8lib.c 第 32 行使用 lua_assert，直接用官方公开头编译失败。

本次解释器 SHA-256 如下。输出列依次为包名、官方、新版。

```text
d4fbd32a7d83c968e384a9ad8e55bd1951dadf85054d06306fd08dc5e2e53ea9  official
7d0be91911b908dab4b96bce67f73033c4c6e3ef1174f9e5e7a6fe4d378eabc5  candidate
30log ok ok
ansicolors ok ok
argparse ok ok
base64 ok ok
classic ok ok
date ok ok
dkjson ok ok
etlua ok ok
fifo ok ok
inifile ok ok
inspect ok ok
json.lua ok ok
lua-csv ok ok
lua-lru ok ok
lua-semver ok ok
lua-toml ok ok
lualogging ok ok
luatz ok ok
lunajson ok ok
middleclass ok ok
penlight ok ok
queue ok ok
say ok ok
semver ok ok
serpent ok ok
tiny-ecs ok ok
version ok ok
lua-path ok ok
sha1 ok ok
lpeg ok ok
lpeglabel ok ok
lua-cjson ok ok
luafilesystem ok ok
lua-term ok ok
csv ok ok
multipart ok ok
```

## 六个模块的配对计时

在上面已验证并解包的临时工作目录中，将 BEFORE 指向上一轮 release 解释器绝对路径。bench.py 与 run.py 共用 runner.py 的模块加载和进程限制。固定 CPU 1，依次轮换三个解释器的六种顺序，预热六组，保留十二组。每个进程先加载模块并完成一次校验，再完整回收，计时区间包含重复操作和结果检查。

```sh
python3 -B "$D/bench.py" "$LUA_SRC/lua" "$BEFORE" "$candidate" >packages.csv
```


可选的四程序对照允许同时保留历史版本和上一版本。下例中 reference、before、after 分别为历史、上一版和当前版。四次预热轮换每个程序的位置，正式计时覆盖全部 24 种排列，每行必须得到一致的校验值。末尾加 --split 可分测编码和解码。原三程序模式仍为 6 次预热、12 次正式计时。

```sh
python3 -B "$D/bench.py" "$LUA_SRC/lua" "$reference" "$BEFORE" "$candidate" >four.csv
```

使用 --fixed 可单独测量四个 JSON 包的解码。Python 在计时前生成同一份紧凑 JSON，32 行对象的字段依次为 id、active、name、counts。所有程序直接读取相同字节，沿用往返测试的逐行检查和总和检查。与 --split 的区别是这里不运行各模块的编码器，避免对象字段迭代顺序影响输入。

```sh
python3 -B "$D/bench.py" "$LUA_SRC/lua" "$reference" "$BEFORE" "$candidate" --fixed >fixed.csv
python3 -B "$D/paired_summary.py" fixed.csv >summary.csv
```

### VM 计数和 CPU 采样

在仓库根目录设置 LUA_SRC 指向 Lua 5.5.1 的 src，先运行 make check-profile。普通 CLI 不输出统计。vm-profile 构建在正常退出时将当前线程的累计计数写入 stderr。只记录事件和操作码，不记录程序内容。在已验证的 LuaRocks 解包目录执行下列命令，ROOT 为 rs-lua 的绝对目录。

```sh
D="$ROOT/tests/thirdparty"
python3 -B "$D/bench.py" --profile "$LUA_SRC/lua" "$ROOT/target/diag/release/lua" --fixed >counts.csv
for engine in c rust; do
    archive="$LUA_SRC/liblua.a"
    if [ "$engine" = rust ]; then archive="$ROOT/target/release/librs_lua.a"; fi
    cc -O2 -pg -no-pie -DLUA_USE_LINUX "$LUA_SRC/lua.c" "$archive" -Wl,--export-dynamic -ldl -lm -lpthread -o "$ROOT/target/sample-$engine"
done
python3 -B "$D/sample_cpu.py" "$ROOT/target/sample-c" "$ROOT/target/sample-rust" "$ROOT/target/sample-results"
```

计数 CSV 中 warm 和 full 是两个独立进程，均含一次预热。delta 为差值，因哈希种子和 GC 时机可能有噪声。dispatch 统计主循环分派含连续加载，prefix_attempt 是函数入口尝试，prefix_stop 是交回主循环的指令。不要把三列相加。已融合的循环体、叶函数和被跳过的元方法指令不逐条计数。Leaf、PrefixReturn 和 FullFrame 统计普通 Lua 调用分支。Byte 和 Library 是内建快速路径。GeneralC 按钩子、可调用对象、动态返回值、栈余量及其他原因互斥分类，OtherC 含不支持的库函数和参数。StackGrow 统计 set_top 增加栈顶，NilSlots 统计补空值数量。GcStep 只计 basic_step。GetHit 和 GetMiss 对应 luaV_get 的直接命中和进入通用查找，SetHit 和 SetMiss 对应 luaV_set_mode。采样只给出主可执行文件的函数自身样本占比，内联代码计入调用者，动态库时间不完整。

## JSON 事件处理

在已校验、解包和编译的工作目录中沿用上述变量。使用同一个 lua-cjson 动态库和三个纯 Lua 编解码器，按顺序解码 96 条事件，通过协程传出有效记录，按 12 个账户汇总、排序并重新编码。每次校验解码结果、排序和总金额。输入在计时前构建。每轮默认重复 25 批，可使用 LUA_BENCH_SCALE 调整次数。

```bash
# README 综合负载使用 25 批。将 1 改成 4 可运行 100 批。
LUA_BENCH_SCALE=1 python3 -B "$D/bench.py" "$LUA_SRC/lua" "$BEFORE" "$candidate" --pipeline >pipeline.csv
```

这是使用第三方实现的合成负载，不能代表生产流量。每个实现两端的校验值应相同，时间按秒记录。

### 同一随机种子的补充对照

默认计时仍使用正常启动的解释器。为区分哈希布局变化和执行耗时，另可编译三个很小的 C 宿主。它们都用同一个分配器和 `lua_newstate`，每轮向三端传入同一随机种子。12 轮分别使用 12 个不同的种子，从零开始，每次加 0x9e3779b9 并保留低 32 位。预热也检查输入。

下面的 `BEFORE_LIB` 指向此前保存的 Rust 静态库，`REPLAY` 指向本页第一节准备好的 LuaRocks 目录。请在仓库根目录执行，按本机情况选择空闲 CPU。

```bash
set -e
cargo build --release --locked --features c-api --lib
D="$PWD/tests/thirdparty"
H="$(mktemp -d "$PWD/target/seeded.XXXXXXXX")"
build_host() {
  cc -std=c11 -O2 -Wall -Wextra -Werror -I"$1" "$D/seed_host.c" "$2" \
    -Wl,--export-dynamic -lm -ldl -lpthread -o "$H/$3"
}
build_host "$LUA_SRC" "$LUA_SRC/liblua.a" official
build_host src/c_api/include "$BEFORE_LIB" before
build_host src/c_api/include target/release/librs_lua.a after
(
  cd "$REPLAY"
  LUA_BENCH_SCALE=4 taskset -c 4 python3 -B "$D/bench.py" --seeded \
    "$H/official" "$H/before" "$H/after" --pipeline >"$H/seeded.csv"
)
```

计时停止后，每个宿主输出全部 96 条 JSON 原文，每条前面带 4 字节大端长度。Python 先逐字节比较三份输入，再检查条数和边界。输入排序不同、记录截断、业务结果不一致均使测试失败。CSV 的 `bytes` 不计长度字段，`payload_sha256` 覆盖含长度字段的全部记录。该文件可直接交给 `tools/perf_gate.py`。这项测试配合常规 CLI 测试使用，衡量的是相同输入下的执行成本，不含进程启动和输出校验时间。

## 第 32 轮上游测试入口

在上述解包目录中运行，另需 LuaUnit 3.3-1。下面的命令只解包缺少的 LuaUnit，使用单独临时目录，不改变原来的 36 包清单。

```bash
curl -fsSL https://luarocks.org/luaunit-3.3-1.src.rock -o luaunit-3.3-1.src.rock
echo 'dd0629d14f63b00774f3e2808d980a98912eabbae10422a3b3c2884e0c7182bf  luaunit-3.3-1.src.rock' | sha256sum -c -
mkdir -p luaunit
unzip -p luaunit-3.3-1.src.rock rock-luaunit-3.3.zip >luaunit/source.zip
unzip -q luaunit/source.zip -d luaunit
python3 -B "$D/upstream.py" . "$LUA_SRC/lua" "$candidate"
```

upstream.py 再次校验每个 Lua 文件的 SHA-256，将入口和所需模块复制到独立临时目录，禁用原生模块搜索，沿用 runner.py 的资源限制。默认比较两端结果，`--strict` 还会因两端共同失败而退出非零。仅比较这四个版本，未覆盖所有可选依赖及平台。

|上游入口|官方 C 与 Rust 的原始结果|
|---|---|
|json.lua 0.1.3 test/test.lua|14 项全过。脚本遇错仍可退出 0，逐行核对通过标记|
|dkjson 2.11 jsontest.lua|默认纯 Lua 模式完成。前三行 JSON 对象按键排序后比较，其余输出逐行比较|
|LuaUnit 3.3 test/run_unit_tests.lua|各执行 187 项，各通过 176 项，相同 11 个失败名。包括正负零、浮点文本显示、递归表输出。随机种子非整数导致的偶发启动失败仍会报错|
|Serpent 0.21 t/test.lua|两端均在第 47 行调用缺失的 loadstring，中止。没有算作通过|

单独探索时设置 `loadstring=load`，同一版本 Serpent 的第 88 行序列化文本比较在 C 上 12 次均失败，Rust 上 12 次均通过。该兼容设置不属于原始测试，差异定位见下节。

### 第 34 轮 Serpent 差异定位

0.21 的 src/serpent.lua 第 63–65 行先把连续下标放进临时数组，然后用这个不断增长的数组判断是否已收录其他键。原例的稀疏表长度为 1。若接着访问 4、7、-1、9，临时数组第 5 项已经存入 9，导致真正访问键 5 时将它跳过。若先访问 5，值可以保留。第 88 行比较失败前，C 端副本已经丢失该键。

serpent_order.lua 通过 __pairs 固定两种顺序，两个解释器均能复现丢键和保留键。此探针记录该固定版本的缺陷。应用应对稀疏键做往返校验，不能依赖偶然的遍历顺序。未改写上游源码、全局 loadstring 或运行时表遍历规则。

### 第 36 轮原生扩展生命周期

在 build.sh 输出目录运行 `python3 -B "$D/native.py" . "$LUA_SRC/lua" "$candidate"`。每端先用 LPeg，再另启进程用 LPegLabel。两组都加载同一套 cjson、LuaFileSystem 和 lua-term。每组创建 256 个协程，检查匹配回调抛出错误对象、JSON 递归深度错误后的恢复、二进制字符串往返、挂起期间完整回收及目录句柄的关闭。每组 192 次恢复、64 次直接取消。

**避免在同一个 Lua 状态混用 LPeg 1.1.0 和 LPegLabel 1.6.0-1。** 首次组合实验两端都报匹配模式错误并在退出时报 invalid pointer。两包 lptypes.h 第 21 行使用相同注册表键 lpeg-pattern，lptree.c 均通过 luaL_newmetatable 注册。共用元表是可见的冲突点，未进一步断定内存错误的唯一原因。此处按状态隔离，两者共存仍未通过。

### 第 38 轮同状态加载方案

在上述解包并构建目录运行 `bash "$D/coexist.sh" "$candidate"`。保留原始 LPeg 和 LPegLabel 文件，单独编译 LPegLabel 1.6.0-1 的临时副本，将注册表中的 lpeg-pattern、lpeg-maxstack 分别改名为 lpeglabel-pattern、lpeglabel-maxstack。两种加载顺序下均检查元表隔离、独立栈限制、加载前创建的模式、错误标签和完整回收。C、Rust 每端 512 轮通过。该方案需要重编译扩展，未更改 Lua 运行时，不能使两个原版二进制自动兼容。

## PGO

按本文开头的步骤校验并解包依赖。将解包目录的绝对路径保存为 `ROCKS`，回到仓库根目录后执行以下命令。仅使用可信的训练输入。

```bash
PGO_FEATURES=full PGO_ROCKS="$ROCKS" bash tools/pgo.sh
```

训练脚本使用 dkjson 和 lunajson 处理独立生成的记录。评估用的 pipeline.lua 不参与训练，但其中两种库与训练集重叠。各次构建共享最后的输出路径，对比时先复制已有产物。

Set `ROCKS` to the absolute path of the verified unpacked packages and run the command from the repository root. Training uses separate input records with dkjson and lunajson. The measured pipeline is held out, with those two codecs in common. Save each binary before rebuilding at the same output path.
