# rs-lua

[![MIT License](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

**简体中文** · [English](README.en.md) · [v0.1.1 更新记录](CHANGELOG.md) · [0.2.0 候选版评估](docs/benchmarks/0.2.0/README.md)

**用 Rust 实现的 Lua 5.5.1 解释器、字节码编译器和可嵌入运行时。** 在仓库根目录执行 `make build`，即可得到 `lua`、`luac` 和供 C/C++ 宿主链接的 `librs_lua.a`。已验证的环境为 Linux x86-64、默认数值配置和 Rust 1.100.1。

## 为什么重写

这次重写从一个实际问题出发：已有的 Lua 脚本、字节码和 C 扩展，换到 Rust 运行时后能否继续工作？项目以官方 C Lua 5.5.1 为对照，重新实现了从词法分析、寄存器分配、指令生成到执行、回收和标准库的完整路径。开发期间，两个解释器分别执行相同的脚本，链接相同的宿主测试，并交叉读写字节码。

- **脚本与工具链。** 用 `lua` 执行源码或本机格式的二进制块，用 `luac` 编译、合并和查看指令。编译器与解释器共享指令定义。
- **嵌入与扩展。** 提供 Lua 公开头文件和静态库。宿主可继续使用 Lua C API，在 Linux 上也可加载与当前 ABI 匹配的原生模块。
- **[Rust 原生嵌入](docs/native-api.md)。** 默认 Cargo 特性 `rust-api` 支持受保护调用、带类型的函数与闭包、模块注册和 GC 句柄。宿主可直接用 `require` 加载模块，用 `call_function` 和 `call_method` 调用成员。原生回调直接进入 Rust，与 C 扩展共享一个运行时。
- **运行时。** 支持闭包、元方法、协程、可关闭变量、增量与分代 GC。VM 对满足条件的数值循环和短函数使用专门的执行路径，遇到类型变化、调试钩子等情况回到通用路径。
- **可核对的行为。** 除了脚本返回值，还测试字节码内容、写入回调边界、内存分配失败后的恢复、跨协程异常传播和 GC 写屏障。

引擎用 Rust 实现，构建时无需下载或链接官方 Lua 引擎。[C 适配层](src/c_api/shim/protect.c) 处理变参及 `setjmp` / `longjmp` 保护边界。C 回调抛错时，保护层先接住跳转，再将状态返回给 Rust，让 Rust 有机会清理临时对象。

Windows x64 用户可参考 [MSVC 构建与验证](docs/msvc.md)。

## 如何选择宿主接口

C 和 Rust 宿主共享同一个 VM、对象、GC 和标准库。Rust 通过 [Rust API](docs/native-api.md) 直接调用内核。静态 Rust 模块可以随宿主编译。所有动态扩展（包括 Rust 编写的 .so）统一通过 Lua C API 和 luaopen_* 入口加载。项目不另设 Rust Plugin ABI。

| 接口 | Cargo（调试版） | Make（发布版） |
|---|---|---|
| Rust（默认） | `cargo build` | `make rust` |
| C 和 Lua CLI | `cargo build --no-default-features --features c-api` | `make` 或 `make build` |
| Rust、C 和 Lua CLI | `cargo build --features full` | `make full` |
| 基础库和 luac | `cargo build --no-default-features` | — |

`full` 只组合 `rust-api` 和 `c-api`。需要过程宏时用 `--features full,rust-macros`。`--all-features` 还会打开诊断等选项。Cargo 默认开启 Rust API，因此直接加 `--features c-api` 也会同时启用两套接口。Cargo 加 `--release` 可生成发布版，输出目录从 `target/debug` 变为 `target/release`。

`rust-macros` 会自动启用 Rust API。只需要 Rust 嵌入时，Cargo 不编译项目的 C 适配层。标准库由 Rust 直接注册，`require` 支持预注册模块和 Lua 文件。此时没有 `package.loadlib`、`package.cpath` 或 C 模块搜索器。需要加载 .so 的 Rust 宿主请改用 `features = ["full"]`，使用宏时选择 `["full", "rust-macros"]`。详见[Rust 接口指南](docs/native-api.md)。

独立宿主仍使用系统链接器和平台库（包括 libc 和 libm）。Cargo 会合并依赖特性，其他依赖启用 `c-api` 时最终产物为双接口。

双接口构建中，VM 普通调用 `math`、`utf8`、`string` 和 `table` 内置函数时可直接执行 Rust 实现。C 宿主仍能通过 `lua_tocfunction` 取出原有 C 包装函数。库初始化和外部 C 回调仍需 C 支持。运行 `make check-native-route` 可在 Linux 上验证调用路径。

## 快速开始

### Rust 调用 Lua 并注册 Rust 函数

在仓库根目录运行 `cargo run --locked --example native_stream` 可体验双向调用。要在相邻目录的 Rust 应用中使用，在其 `Cargo.toml` 中加入以下依赖。

```toml
[dependencies]
rs-lua = { path = "../rs-lua" }
```

`src/main.rs`

```rust
use rs_lua::rust_api::{Lua, Result};

fn main() -> Result<()> {
    let mut lua = Lua::new()?;
    let twice = lua.create_function(|_, n: i64| Ok(n * 2))?;
    lua.set_global("twice", twice)?;
    let answer: i64 = lua.eval("return twice(21)")?;
    println!("{answer}");
    Ok(())
}
```

在应用目录执行 `cargo run`，Lua 调用 Rust 函数后打印 `42`。需要加载 C 扩展时，在依赖中加入 `features = ["full"]`。

### 命令行和 C 嵌入

以下命令构建 CLI 和 C 库。准备 Rust 1.100.1、Cargo、GNU Make、C11 编译器和 `ar`。仓库包含 [Rust 工具链配置](rust-toolchain.toml)。在仓库根目录执行：

```sh
make build
target/release/lua -v
target/release/lua -E -e 'print(6 * 7)'
printf '%s\n' 'local x = 21; print(x * 2)' >target/example.lua
target/release/luac -o target/example.luac target/example.lua
target/release/lua -E target/example.luac
```

两次计算都应打印 `42`。只需要离线编译器时，运行 `cargo build --release --locked --no-default-features --bin luac`。

### 嵌入 C/C++ 宿主

[最小示例](examples/embed.c) 创建 Lua 状态、加载代码、传入参数、保护调用并核对结果。Linux 上的编译命令如下。

```sh
cc -std=c11 -O2 -Isrc/c_api/include examples/embed.c target/release/librs_lua.a \
  -Wl,--export-dynamic -ldl -lm -lpthread -o target/embed
target/embed
```

示例应打印 `42`。宿主加载动态扩展时，需要向模块提供 Lua API 符号。上面的链接选项会导出可执行文件中的符号。扩展的 Lua 版本、目标架构和数值类型配置也需匹配。

公开函数和符号见 [C API 清单](docs/api-status.csv)。

## 性能

当前 VM 统一使用常规分派。旧构建命令中的 `plain-dispatch` 仍可使用，启用它不会切换执行路径。下方历史数据来自之前的 VM，评估当前版本请运行[综合测试套件](benchmarks/lua-suite/README.md)。

以下是一次历史测试中 release 版本与官方 C Lua 5.5.1 的对照。Linux x86-64 同机固定 CPU，每项轮换执行顺序，测量 12 轮。下表取进程 CPU 时间中位数，耗时比为 Rust 除以 C，越低越快。

| 负载 | C Lua（ms） | rs-lua（ms） | 耗时比 |
|---|---:|---:|---:|
| 整数循环 | 108.21 | 15.78 | 0.15× |
| 浮点累加 | 27.47 | 15.71 | 0.57× |
| 简单加法函数 | 57.65 | 13.48 | 0.23× |
| 数组读取 | 16.02 | 7.92 | 0.49× |
| 闭包更新整数上值 | 69.30 | 61.72 | 0.89× |
| 增量 GC 下的表分配 | 20.73 | 30.11 | 1.45× |
| 分代 GC 下的表分配 | 33.74 | 39.11 | 1.16× |
| 10 万次协程切换 | 17.70 | 25.14 | 1.42× |

**综合负载。** 用四个第三方 JSON 库分别处理事件，依次执行解码、协程传值、分组汇总、排序、重新编码及结果校验。本次单独复测使用 Linux x86-64 的 `full` 构建，每个库运行 12 轮，每轮 25 批，每批 96 条记录。按每轮 Rust 与 C 的耗时比取中位数，使用同一原生扩展的 lua-cjson 为 **1.30×**，纯 Lua 的 dkjson 为 **1.37×**、json.lua 为 **1.45×**、lunajson 为 **1.59×**。

不同负载的耗时比不能直接平均成应用整体速度。可查看[历史运行时数据](docs/benchmarks/runtime.csv)、[综合负载](docs/benchmarks/pipeline.csv)、[六个单包负载](docs/benchmarks/packages.csv)、[计时脚本](tools/runtime_matrix.py)和[第三方负载复测方法](tests/thirdparty/README.md)。第三方负载 CSV 中的 `c` 是官方版本，`before` 和 `after` 分别是本轮优化前后的构建。计时单位为秒。

### 可选的 CLI 性能优化

Linux 上安装固定 Rust 工具链对应的 `llvm-tools-preview` 后，可用下面的命令生成双接口 Lua 解释器。脚本先编译插桩版本，运行训练用例，再用收集到的执行频率重新编译。省略 `PGO_FEATURES` 时使用 `c-api`。这条命令只生成 CLI，普通 Cargo 构建保持原有配置。

```bash
rustup component add llvm-tools-preview
PGO_FEATURES=full bash tools/pgo.sh
```

产物路径见脚本末行。可选的 [JSON 训练](tests/thirdparty/README.md#pgo) 需要已校验的第三方包。请用实际工作负载复测，部分程序可能变慢。

## 兼容性与验证范围

| 项目 | 已验证的范围 |
|---|---|
| 公开 ABI | 156 个函数、1 个数据符号，C11 和 C++17 原型、链接及调用检查 |
| 官方测试 | Debian 12 上两端均通过原版 `all.lua`，包含私有测试接口 `T`，无命令豁免。完整 `api.lua` 另对照 177,683 条事件 |
| 字节码 | 34 组源码，每端 136 次往返逐字节一致，另有 412 个写入回调位置对照 |
| 第三方生态 | [36 个包](tests/thirdparty/README.md)的代表性操作，包括 31 个纯 Lua 包和 5 个 C 扩展 |

结果限定在已测平台和用例。第三方模块仅做冒烟测试。非默认 ABI、极端内存压力与回收时机需单独验证。只加载可信字节码与动态库，默认运行时不提供安全沙箱。

### 在本地复验

`make test` 运行 Rust 测试和本项目的 C 宿主测试。双端对照还需要 Python 3、C++17 编译器、常用二进制工具，以及已构建的官方 Lua 5.5.1 和对应测试套件。将下面两个路径替换为本机绝对路径，确保官方源码目录含 `lua`、`luac` 和 `liblua.a`。

在 Linux 上，`make check-api-matrix` 依次测试默认 Rust、仅 C 和双接口模式，并检查官方字节码互换、动态扩展及调用路径。需要设置 `LUA_SRC`，使用 GNU ld。结束时发布目录保留双接口构建。

```sh
export LUA_SRC=/path/to/lua-5.5.1/src
export LUA_TESTS=/path/to/lua-5.5.1-tests
make check-api-matrix
make check
make check-native-only
make check-native-official
make check-native check-native-route check-native-cdylib
make official official-api host-corpus
make check-age-barrier check-dump-blocks check-large-dump check-cross-error
python3 -B tools/abi.py "$LUA_SRC" --strict
make official-all-private official-api-full official-layout official-gc
```

完整测试需要官方 `lua.o` 和兼容的 libc。有关 Debian 12 环境及 `main.lua:584` 进程时序的说明见[原版全量复验](docs/validation.md)。

在 Linux 上可单独执行 `make check-p0`，串行运行稳定性检查，包括每端 1,000 万次协程生命周期测试。严格 ABI、独立 all.lua 和 `make check-soak-day` 需单独验收。长测按单个二进制快照累计 86,400 CPU 秒，运行期间保留该快照及日志。

## 源码导航

| 目录 | 职责 |
|---|---|
| [src/cli](src/cli) | 解释器、交互模式和编译器命令行 |
| [src/defs](src/defs) | 对象布局、值标签和指令格式 |
| [src/core](src/core) | 词法、语法、编译、字节码、VM、调用栈、协程、表和垃圾回收 |
| [src/libs](src/libs) | 标准库、模块加载、辅助 API 和缓冲区 |
| [src/c_api](src/c_api) | 由 Rust 直接导出的 Lua 核心 API。core 保留运行时操作与私有桥接，libs 和 shim 仍提供标准库及保护调用等入口 |
| [src/rust_api](src/rust_api) | Rust 宿主、类型转换、强弱句柄和原生扩展注册 |
| [src/ffi](src/ffi)、[src/c_api/shim](src/c_api/shim)、[src/c_api/include](src/c_api/include) | C 接口、回调保护和公开头文件 |
| [tests](tests)、[tools](tools)、[docs](docs) | 宿主与脚本测试、对照工具、设计说明和原始测量记录 |

从官方源码定位实现，可查阅[源文件映射](docs/source-map.md)和[核心函数映射](docs/core-map.md)。

## 参照

[Lua 官方网站](https://www.lua.org/) · [Lua 5.5 参考手册](https://www.lua.org/manual/5.5/)

## 许可证

rs-lua 和过程宏包 `rs-lua-rust-macros` 均采用 [MIT 许可证](LICENSE)。

`src/c_api/include/` 下的五个头文件来自官方 Lua 5.5.1 发行包。Lua 版权声明和 MIT 许可全文见 [lua.h](src/c_api/include/lua.h)。
