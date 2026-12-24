# rs-lua Windows 性能实验交接书 · AMD Ryzen 7 5800

交给本地 AI 直接执行。无需云端目录、会话记录、Linux 二进制或任何令牌。使用 Windows x64 实体机。预期 CPU 为 AMD Ryzen 7 5800 8-Core Processor（Zen 3），先核对实际型号。目标是解释性能差距，交付证据。全程只使用新工作目录，不改现有项目、不提交、不推送、不启用 CI、不关闭安全功能。不要启动 24 小时长测。任何工具不可用时记录原因，继续能完成的步骤。

## 1. 研究从哪里开始

仓库 https://github.com/owllyi/rs-lua ，研究分支 research/v62-cost-study，代码基准 341971957d22bf14d910c194790f283244c48342。本交接提交仅新增文档和工具。上游基准为官方 C Lua 5.5.1，Rust 1.100.1，默认研究普通 release full，无 PGO。比值始终是候选耗时除以同轮基准耗时，越低越好。初期目标 ≤1.10，计划目标 ≤1.05。分别报告每项，禁止用单项达标宣称全项目达标。相对 0.1.1 的回归另列，未跑写未测。

按需阅读 docs/msvc.md 及 docs/base 下的 v62-loop、v62-layout、v62-blocks、v62-full-layout 各 README.md。源文件重点为 src/core/lvm/runtime/execute.rs 的 luaV_execute、src/core/lvm/runtime/numeric.rs 的 float_loop、src/defs/lopcodes.rs 的 op，以及官方 lvm.c 的 vmfetch、OP_ADD、OP_FORLOOP。

已有 Linux x86-64 数据来自 Intel Xeon 8573C 环境，不能代替 Zen 3 结果。

- 延迟读取计数与索引的 lazy 方案保留标签检查，FORLOOP 从 56 减至 46 条，但默认布局反而较慢。outline 仅禁止内联 float_loop，未执行浮点运算的整数循环也受影响。改变链接布局后收益可以反转。
- 上轮在完整 outline VM 固定入口，分别移动 X（ADD 前 20 条）和 T（取指、解码和间接跳转共 12 条、40 字节）。X 移动 32 字节时整数、数组和异或的耗时比分别为 0.948、0.921、0.994。T 移动 32 字节分别为 0.910、0.908、0.918。
- 第二批固定 X，T 每 8 字节换位置。T 完整落在一个 64 字节区间时，对跨区间的中位耗时比为 0.8991、0.9138、0.8981。指令序列相同。地址变化也会改变分支地址低位。没有硬件计数器证据证明是缓存未命中。
- 本机要区分四种解释。①执行指令更多。②单位指令花费周期更高。③前端供给或分支预测受布局影响。④频率、调度或测量干扰。XOR 不执行 ADD，可区分局部和全局效应。调试器可改写循环槽，禁止删除类型、字节码、Hook 或中断检查。

## 2. 取得独立环境

使用新目录中的 x64 Developer PowerShell。先检查 Git、Python 3.12+ x64、Visual Studio 2026 C++ x64 和 Windows SDK、rustup 的 MSVC 工具链。每条外部命令检查退出码，失败不要沿用旧产物。已有检出可用 git worktree add --detach 创建隔离目录。下面假定新 clone，目录名若已存在则换名。

```powershell
git clone --single-branch --branch research/v62-cost-study https://github.com/owllyi/rs-lua.git rs-lua-zen3
cd rs-lua-zen3
$base = '341971957d22bf14d910c194790f283244c48342'
$guide = git log -1 --format=%H -- docs/base/zen3-windows/README.md
git switch --detach $guide
git rev-parse HEAD
git diff --exit-code $base HEAD -- src tools tests Cargo.toml Cargo.lock build.rs c-api rust-toolchain.toml
if ($LASTEXITCODE -ne 0) { throw 'Source revision mismatch' }
$V = 'docs/base/zen3-windows'
$O = 'target/zen3-results'
New-Item -ItemType Directory -Force $O | Out-Null
Get-CimInstance Win32_Processor | Select-Object Name,NumberOfCores,NumberOfLogicalProcessors
Get-CimInstance Win32_OperatingSystem | Select-Object Caption,Version,BuildNumber
Get-CimInstance Win32_ComputerSystem | Select-Object HypervisorPresent
powercfg /getactivescheme
rustc -Vv
cargo -V
python -V
where.exe cl
where.exe link
```

若有交接提交的完整 SHA，直接将 $guide 设为该 SHA。若后续分支已改动，使用指定 SHA 或在基准提交另建 worktree，仅从交接包复制 docs/base/zen3-windows 三个文件。必须核实 rustc 1.100.1 和 x86_64-pc-windows-msvc。未安装则用 rustup 安装对应官方工具链，若确实不可用应记录失败，其他版本仅标为探索性。检查 RUSTFLAGS、CARGO_ENCODED_RUSTFLAGS、CARGO_TARGET_DIR、CL、LINK 和用户 Cargo 配置，避免继承 PGO、target-cpu=native、调试或插桩参数。记录版本、提交、参数和安全特性状态，避免导出整个环境变量表。

## 3. 构建 C 对照与 Rust full

优先复用来源明确且相同配置的官方 Lua 5.5.1 src，须含 lua.exe、luac.exe、lua.lib 和头文件。否则从 https://www.lua.org/ftp/ 下载官方压缩包，核对官网 SHA256 后再解压。以下在全新目录构建静态库，排除两个 main 和可选合并源。保留 /O2 /MD。若使用已有目录，仅设置 LUA_SRC 后从版本检查继续。

```powershell
curl.exe -fSL https://www.lua.org/ftp/lua-5.5.1.tar.gz -o target/lua-5.5.1.tar.gz
Get-FileHash target/lua-5.5.1.tar.gz -Algorithm SHA256
# 对照官网校验通过后继续
tar.exe -xzf target/lua-5.5.1.tar.gz -C target
$env:LUA_SRC = (Resolve-Path target/lua-5.5.1/src).Path
Push-Location $env:LUA_SRC
$files = @(Get-ChildItem *.c | Where-Object { $_.Name -notin @('lua.c','luac.c','onelua.c') } | ForEach-Object Name)
cl.exe /nologo /O2 /MD /c @files
if ($LASTEXITCODE) { throw 'C objects failed' }
lib.exe /nologo /OUT:lua.lib *.obj
if ($LASTEXITCODE) { throw 'C archive failed' }
cl.exe /nologo /O2 /MD lua.c lua.lib /Fe:lua.exe
if ($LASTEXITCODE) { throw 'lua failed' }
cl.exe /nologo /O2 /MD luac.c lua.lib /Fe:luac.exe
if ($LASTEXITCODE) { throw 'luac failed' }
Pop-Location
& "$env:LUA_SRC/lua.exe" -v
& "$env:LUA_SRC/luac.exe" -v
.\tools\msvc.cmd
if ($LASTEXITCODE) { throw 'MSVC matrix failed' }
.\tools\msvc.cmd compare
if ($LASTEXITCODE) { throw 'Comparison failed' }
Copy-Item target/msvc/comparison.csv $O
```

仓库 compare 会检查 19 个场景的结果。保留原表，它不绑核。正式实验使用同一 tools/msvc_host.c 的 target/msvc/official.exe（C）和 target/msvc/full.exe（Rust 双接口），不能拿 target/msvc/c.exe 当官方 C。两个宿主都接收一个 .luac 路径，返回整数或浮点位模式和 QueryPerformanceCounter 纳秒。计时范围是 lua_pcall，排除编译、文件加载和进程启动。若三模式构建有无关阻碍，按 tools/msvc.cmd 的 :compare 只编译同一宿主并链接官方 lua.lib 与 full 的 rs_lua.lib，记录跳过项。结果不一致立即停止对应组合的性能比较。

## 4. P0 无采样基线

接电，关闭大负载，保持同一电源方案和默认 Boost，记录温度、频率及降频。用 CPU 拓扑工具确认两个不同物理核心对应的逻辑编号，不假定 2 和 4 一定可用。尽量让其 SMT 同胞空闲。不改 BIOS、VBS、Hyper-V、内存完整性或杀毒设置。分别串行执行，替换示例编号。每次使用新输出目录。脚本会让本次 Python 进程绑核，子进程继承，用任务管理器复核。

```powershell
$A=2
$B=4
python "$V/bench.py" smoke "$env:LUA_SRC/lua.exe" target/msvc/full/release/lua.exe
if ($LASTEXITCODE) { throw 'Smoke failed' }
python "$V/bench.py" $A "$O/coreA" | Tee-Object "$O/coreA.log"
if ($LASTEXITCODE) { throw 'Core A failed' }
python "$V/bench.py" $B "$O/coreB" | Tee-Object "$O/coreB.log"
if ($LASTEXITCODE) { throw 'Core B failed' }
python "$V/summary.py" "$O/coreA" "$O/coreB" | Set-Content -Encoding ascii "$O/summary.csv"
```

|用例|工作量与预期返回|作用|
|---|---|---|
|p01|整数累加 2000 万次，200000010000000|ADD 和循环回边|
|p06|60 × 32768 次数组读，32213237760|GETTABLE、ADD 和回边|
|xor|800 万次异或，8000000|无 ADD 的对照|
|float|浮点步长 200 万次，2000001000000|检查浮点分支代价|

官方 luac -s 生成相同字节码，各宿主共用。脚本先用 C 标定约 300 ms，再预热两轮、随机轮换 12 轮。两核合计 192 条正式记录。每个核心单独标定，跨核心只比较比值。反汇编 .listing 核实 XOR 无 ADD。pmu 子目录另生成约 15 秒的长用例供采样，记录具体秒数和总内层迭代数。PMU 文件与短测不同，不可混用分母。断言或超时保留日志，修复后换新目录重跑。每条正式记录保留，不单删异常值。

## 5. P0 确认 AMD uProf 在本机能采什么

使用 [AMD uProf 官方入口](https://www.amd.com/en/developer/uprof.html) 的 Windows x64 安装包。安装或提权由机器所有者按本地权限决定。若无权限，先完成纯计时与反汇编，记录驱动限制。不要为计数器降低系统安全级别。参考 [AMD 57368 数据采集说明](https://docs.amd.com/r/en-US/57368-uProf-user-guide/Data-Collection-With-CLI) 和 [预定义配置](https://docs.amd.com/r/en-US/57368-uProf-user-guide/Predefined-Sampling-Configuration)。

从开始菜单或安装目录找到 AMDuProfCLI.exe，按实际路径调用。保存版本、可用配置与事件。若版本语法不同，以安装版帮助及 GUI 列表为准。找不到 CLI 时用 GUI 截图记录。不要假设 Ryzen 客户端支持所有 EPYC 事件或 Intel Top-down 指标。

```powershell
$prof = (Get-Command AMDuProfCLI.exe -ErrorAction Stop).Source
(Get-Item $prof).VersionInfo.ProductVersion
& $prof info --list collect-configs 2>&1 | Out-File "$O/configs.txt"
& $prof info --list pmu-events 2>&1 | Out-File "$O/events.txt"
& $prof collect --help 2>&1 | Out-File "$O/collect-help.txt"
```

优先使用 GUI 的 CPU Profiling → Launch Application。第一条探针使用 target/msvc/full.exe，参数为 coreA/pmu/p01.luac 的绝对路径并加引号，工作目录设仓库根，选择本机列出的硬件事件配置。先确认能采到目标进程、非零时钟周期和退休指令事件。仅看到时间采样不算 PMU 可用。检查驱动、权限、系统虚拟化状态、其他分析器占用，记录原始错误。不要同时运行其他采样器。

### 采集矩阵

1. 首先在核心 A 跑 official 和 full，分别跑 p01、p06、xor。全部使用 coreA/pmu 下同一个用例文件，不能给 Rust 单独重标工作量。每个组合至少 3 次，按轮交替启动顺序。G0 共 18 次。先手工确认一轮，再按本机 CLI 帮助自动化。若进程无法固定到核心，标注未绑核，按 PID 和时间窗过滤，不能与绑核的周期计数混算。
2. G1 和 G2 按可用性分别加测。若有稳定差异，在核心 B 重复关键组合，复用核心 A 的长文件。若时间有限，优先保全 G0，再做 G1，最后做 G2。每次保留事件名称、单位、计数域、采样周期、复用占比、目标 PID、可执行文件哈希、用例哈希和原始导出 CSV。记录中断、温度异常和缺失计数。
3. 采样工具里尽量限定目标应用、用户态和单线程，避免系统总量混入。先关闭调用栈采集做计数，如需定位再单独开栈或 IBS。每组事件少量同时采，出现严重复用或丢样则拆组重跑。若仅支持系统或核心总量，标记为辅助证据，不当作进程数据。
4. GUI 进入分析页，定位 official.exe 或 full.exe 的热点模块、函数及指令，导出表格和反汇编。MSVC 静态宿主的 VM 通常在 exe 内。找不到符号时先按模块相对地址记录，保留匹配的 exe、PDB 在本地。可另建带符号版，用 Rust release debuginfo、C /Zi、链接 /DEBUG:FULL /INCREMENTAL:NO /OPT:REF /OPT:ICF，重新计时并独立编号，绝不将另一个构建的 PDB 套到原二进制。

|组|优先选择的 AMD 事件语义，按实际可用性|目的|
|---|---|---|
|G0|退休指令、未暂停核心周期、退休分支、退休误预测分支|分清指令量和每条指令周期|
|G1|L1I 取指请求及未命中、ITLB、取指停顿、解码器或操作缓存供给、间接分支误预测|区分取指供给和预测问题|
|G2|可用时分开采 IBS Fetch 和 IBS Op，辅以数据缓存及加载延迟|定位取指延迟、重定向、数据依赖热点|

**计数和采样严格区分。** 软件仅显示 Samples、百分比、热点排行时，不能当成精确事件总数。仅在工具提供同一测量域、同时段、有效缩放的实际计数或明确的派生指标时计算 IPC 等，否则填 NA。缺 IBS、PMC 或事件时继续返回可用结果，不猜数值。软件时间采样只能说明时间集中位置。长文件的 PMU 可能包括启动和加载，而 QPC 只含调用，分别列出，不能相除。相同工作量优先比较每次迭代周期，禁止用带分析器的耗时替换无采样基线。

## 6. P1 验证 Rust 代码组织与布局

在 P0 成功后进行。沿用同一官方静态宿主、工具链和编译选项。原仓库保持干净。每个变体使用不同路径。下例在原仓库根执行，先测 lazy 和 outline。pair 为可选交互组。variant.py 必须从未修改的根目录调用，目标必须是新副本。下例使用 x64 Developer PowerShell，确保 link.exe 是 MSVC 版本。

```powershell
foreach ($m in @('lazy','outline','pair')) {
  $dest = Join-Path (Split-Path $PWD.Path -Parent) "rs-lua-zen3-$m"
  git worktree add --detach $dest HEAD
  if ($LASTEXITCODE) { throw 'Use a fresh worktree path' }
  python docs/base/v62-loop/variant.py $dest $m
  if ($LASTEXITCODE) { throw 'Variant failed' }
  git -C $dest diff --stat
  git -C $dest diff -- src/core/lvm/runtime
  $build = Join-Path $dest 'target/msvc/full'
  cargo build --manifest-path "$dest/Cargo.toml" --target-dir $build --release --locked --features full --lib --bin lua
  if ($LASTEXITCODE) { throw 'Variant build failed' }
  $exe = "$O/$m.exe"
  link.exe /nologo target/msvc/host.obj "$build/release/rs_lua.lib" legacy_stdio_definitions.lib kernel32.lib userenv.lib ntdll.lib ws2_32.lib bcrypt.lib advapi32.lib dbghelp.lib synchronization.lib "/out:$exe"
  if ($LASTEXITCODE) { throw 'Variant link failed' }
  foreach ($f in @('docs/base/v62-loop/slots.lua','tests/dispatch_edges.lua','tests/while_dispatch.lua')) {
    & "$build/release/lua.exe" -E $f guard
    if ($LASTEXITCODE) { throw 'Variant behavior mismatch' }
  }
  python "$V/bench.py" $A "$O/$m-A" $exe | Tee-Object "$O/$m-A.log"
  if ($LASTEXITCODE) { throw 'Variant A failed' }
  python "$V/bench.py" $B "$O/$m-B" $exe | Tee-Object "$O/$m-B.log"
  if ($LASTEXITCODE) { throw 'Variant B failed' }
  python "$V/summary.py" "$O/$m-A" "$O/$m-B" | Set-Content -Encoding ascii "$O/$m-summary.csv"
}
```

每个变体单独比较同轮 full 和 official。若 Windows 换行导致整文件差异，先 git diff --ignore-space-at-eol 核对。lazy 只应改变 FORLOOP 读取顺序，outline 只应给 float_loop 加 inline(never)，pair 合并两处。禁止将变体合入主线。若有稳定差异，用 P0 同一长文件复测变体 G0，优先比较 full 与 lazy、full 与 outline。没有稳定差异也要报告。

### Windows 布局验证边界

用 dumpbin /DISASM 或 llvm-objdump -d 配合 uProf 热点 RVA，辨认取指、推进 PC、提取操作码、范围分支、跳转表直至间接跳转。记录每个高频副本的起始 RVA、长度 L、起点模 64 的余数 r、是否 r+L>64，必要时也记录模 32。X 记录 ADD 的取值和标签分支，另列 FORLOOP。保存反汇编片段和定位依据。未能可靠定位写未知。若 L 大于 64，直接报告覆盖区间数。记录模块基址，不以 ASLR 的页级变化冒充块内偏移变化。

上轮 build.py 绑定 ELF、GNU as、LLD 和特定基本块标签，不可在 MSVC 上直接运行。Windows 原生编译器可能生成不同长度或多处分派。不同源码构建之间只做相关性判断。只有能证明入口、相邻热块、寄存器、指令及控制流均相同，且唯一改动为目标块位置时，才称为单因素布局复现。无法做到时交付基线、变体实测和地址表即可，标明 Windows 尚未单独验证布局因果。不要通过往热路径插入会被执行的 NOP 制造结论。

## 7. 判读与停止条件

- 每次对照逐项校验结果。summary.csv 中 ratio 为配对中位比，MAD 为比值绝对中位差，lo95 与 hi95 为固定种子 10000 次按轮重采样的描述性区间。两核分列。若方向相反或区间跨 1，追加一批独立计时，改变随机种子并说明，仍不稳定就写无结论，不挑最快布局。单项 ≤1.10 只算该项初步过线。原始 19 项另列，真实业务性能未验证。
- 若有可比总量，计算 IPC = 退休指令 / 核心周期，CPI 为其倒数，分支误预测率 = 误预测 / 退休分支，MPKI = 1000 × 误预测 / 退休指令。按内层次数归一化指令与周期，P06 还包含建表和外层循环。用同次测量检验周期比 = 指令比 × CPI 比。频率、调度和等待影响墙钟，不能直接把周期比当墙钟比。
- 指令比明显偏高且 CPI 相似，优先检查 VM 额外逻辑。如果指令下降但周期上升，检查 IPC 和取指、分支、数据事件。若 XOR 同步改善，支持公共机制。仅 ADD 用例改善，优先查局部路径。只有同地址控制及 PMU 证据一致，才进一步支持具体硬件解释。L1I 没有异常时，不应把跨界现象直接命名为缓存未命中。
- Linux 约 10% 收益只是假设，Windows 没有复现也属于有效结论。缺计数器、无符号、无法构建变体均不阻断其他独立实验。涉及安装、管理员授权或安全设置，遵守本机权限，不替用户做安全降级。

## 8. 最终交付给 Louis

在 target/zen3-results 写 REPORT.md，按以下结构填全，再生成本地 ZIP。不要自动上传或提交。保留原始 PMU 会话、PDB 和 exe 在本机以便复查。分享包只含已脱敏的 Markdown、CSV、版本清单、必要日志、脚本、哈希、事件配置、反汇编片段、字节码与列表。剔除用户名、绝对私人路径、序列号、令牌及无关进程数据。

1. 一句话结论、可信度、首要瓶颈、还有哪些不能证明。
2. 环境表。CPU、拓扑、Windows、虚拟化、工具版本、提交、选项、频率温度、核编号、程序与字节码 SHA256。
3. 逐用例结果。编号、主机、对照、核、样本数、配对比、区间、胜次、是否 ≤1.10、是否 ≤1.05。
4. PMU 表。每行写 host、case、run、scope、event、unit、value、sample/count、iterations、multiplex、IPC、MPKI 和来源文件。缺项填 NA 和原因。
5. 布局表。构建、模块、热点、RVA、长度、模 64、跨界、对应采样与证据。列出符合和反驳原假设的数据。
6. 失败记录。精确命令、退出码、脱敏错误、已完成项、影响范围。最后给出一个优先验证动作及判定条件。

本交接包已在 Linux 上用官方 5.5.1 和同提交 Rust 基线校验四个负载的返回值。Windows 工具链、绑核和硬件采样尚未在目标机验证，以本地日志为准。
