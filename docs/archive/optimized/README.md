# rs-lua 标准库候选版

基于 bfa9abc09f0a00b4483bfa9ffa6ffbaa416eb1f7。用 git apply stdlib.patch 应用到该提交的独立工作树。Full Release 用 cargo build --release --locked --no-default-features --features full 构建。Rust 1.100.1，官方 C Lua 5.5.1，Linux CPU 2、3，无 PGO/JIT。

- data/report.csv 为项目 36 个场景，每 CPU 各 10 轮，C 校准 16 ms。opt 为候选，base 与 repeat 为相同主线。比值小于 1 表示耗时下降。核心组合 0.98949，主线自身重复比值 1.02119。无充分依据宣称全局加速。
- data/recheck.csv 为选择的六项，每 CPU 各 15 轮，原主线校准 45 ms。只看单项。各组目录保留 time.csv 与 meta.json。
- data/micro/summary.csv 的 static 是候选，main 是主线。每 CPU 各 8 轮。table.shift64 为头插再头删。表操作保留写屏障、溢出检查、代理表和扩容回退。跨表快速路径不处理同表重叠。
- short.log 两列分别为单开 type 与关闭、重复关闭与关闭之比。使用上一轮审查留下的同一开关程序，独立于本次候选。 type 有专项收益，尚未加入候选。math 与 string 保持原有直调。未更改 package、io、os。
- 通过 65 项 Rust 单测、29 项官方与配套脚本、25 个 C 宿主、双 GC 模式标准库回归、40,000 次随机插删和第一轮的差分夹具。纯 c-api 和 rust-api 分别运行 cargo check。未进行私有 testC 全量、跨平台或长测。
- 脚本为本机记录，依赖上轮审查的目录、已校验的第三方包与工具。D 为本轮输出目录，A 为上轮审查目录，B 为主线解释器。补丁已包含新增的独立回归测试和 Makefile 接入。
加长复测的模板耗时增加 13.70%，middleclass 增加 6.13%。建议保留候选，先排查独立编译造成的回退。
