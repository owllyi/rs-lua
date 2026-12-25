# rs-lua

[![MIT License](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

[简体中文](README.md) · **English** · [v0.1.1 release notes](CHANGELOG.md) · [0.2.0 candidate assessment](docs/benchmarks/0.2.0/README.md)

A Rust implementation of the Lua 5.5.1 interpreter, bytecode compiler and embeddable runtime. The project aims to run existing Lua scripts, binary chunks and C extensions. The reference configuration is Linux x86-64 with Lua's default numeric types and Rust 1.100.1.

The compiler, VM, garbage collector and standard libraries share a single runtime. Building it requires no upstream Lua engine. A small [C adapter](src/c_api/shim/protect.c) handles variadic calls and catches C jumps before control returns to Rust.

## Choose a host interface

| Interface | Cargo (debug) | Make (release) |
|---|---|---|
| Rust (default) | `cargo build` | `make rust` |
| C and Lua CLI | `cargo build --no-default-features --features c-api` | `make` or `make build` |
| Rust, C and Lua CLI | `cargo build --features full` | `make full` |
| Base library and luac | `cargo build --no-default-features` | — |

`full` combines only `rust-api` and `c-api`. Use `--features full,rust-macros` for procedural macros. `--all-features` also enables diagnostics and other options. Adding `--features c-api` to the Cargo defaults enables both APIs. Add `--release` to move Cargo output from `target/debug` to `target/release` and enable release optimizations.

The [Rust API](src/rust_api) accesses the VM directly. Rust modules can be compiled into the host. All dynamically loaded Lua extensions, including Rust-built shared objects, use the Lua C API and a `luaopen_*` entry point. There is no separate Rust plugin ABI.

`rust-macros` enables the Rust API automatically. A standalone Rust host registers standard libraries directly and builds without compiling the project's C shim. It can require preloaded modules and Lua files. It has no `package.loadlib`, `package.cpath` or C searchers. Hosts loading shared libraries must select `features = ["full"]` or `["full", "rust-macros"]`. See [Rust guide](docs/native-api.md) in Chinese.

Standalone hosts still use the system linker and platform libraries including libc and libm. Cargo unifies features, so a dependency enabling `c-api` can select a dual build.

In dual builds the VM can call Rust implementations of `math`, `utf8`, `string` and `table` functions directly. C hosts still get the C wrappers from `lua_tocfunction`. Library initialization and foreign callbacks still require C support. Run `make check-native-route` on Linux to verify both paths.

## Build and run

### Call Lua and register a Rust function

Run `cargo run --locked --example native_stream` in the repository for a working example. For a Rust application next to this checkout, add the dependency to its `Cargo.toml`.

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

Run `cargo run` in the application directory. Lua calls the Rust function and the host prints `42`. Add `features = ["full"]` to the dependency to load C extensions.

### CLI and C embedding

For the CLI and C library, install Rust 1.100.1, Cargo, GNU Make, a C11 compiler and ar. Run from the repository root.

```sh
make build
target/release/lua -v
target/release/lua -E -e 'print(6 * 7)'
printf '%s\n' 'local x = 21; print(x * 2)' >target/example.lua
target/release/luac -o target/example.luac target/example.lua
target/release/lua -E target/example.luac
```

Both calculations print 42. For the offline compiler alone, run `cargo build --release --locked --no-default-features --bin luac`.

### Embed in C or C++

```sh
cc -std=c11 -O2 -Isrc/c_api/include examples/embed.c target/release/librs_lua.a \
  -Wl,--export-dynamic -ldl -lm -lpthread -o target/embed
target/embed
```

The [example](examples/embed.c) prints 42. On Linux the linker option exposes symbols to dynamically loaded modules. Match the Lua version, target architecture and numeric configuration. The Cargo package is `rs-lua` and the library is `rs_lua`. Applications using the previous Rust interface may require source changes.

## Performance and compatibility

The VM uses a single dispatch path. The `plain-dispatch` feature remains accepted for build compatibility and has no effect. The figures below describe an earlier VM. Use the [workload suite](benchmarks/lua-suite/README.md) to measure this version.

Historical Linux x86-64 measurements show Rust/C elapsed time ratios of 0.15 for an integer loop, 0.49 for array reads, 1.45 for incremental GC allocation and 1.42 for coroutine switching. These figures apply to that build and workload. See the [historical runtime data](docs/benchmarks/runtime.csv).

A separate Linux x86-64 run of the `full` build measured JSON decoding, coroutine handoff, grouping, sorting, encoding and verification. Each of 12 rounds processed 25 batches of 96 records. Median per-round Rust/C time ratios were **1.30×** for lua-cjson using the same extension, **1.37×** for dkjson, **1.45×** for json.lua and **1.59×** for lunajson. The [pipeline](docs/benchmarks/pipeline.csv) and [six package benchmarks](docs/benchmarks/packages.csv) report CPU seconds for official Lua (`c`) and builds before and after optimization. See the [replay instructions](tests/thirdparty/README.md).

Checks cover 156 public functions and one data symbol, C11 and C++17 hosts, bidirectional bytecode exchange, loadable modules and official tests. Results apply to the tested platform and configurations. See [validation details](docs/validation.md) for the private test driver, libc behavior and process timing limitations.

Load only trusted bytecode and native extensions. The default runtime is not a sandbox. See the [Windows MSVC guide](docs/msvc.md) for platform-specific checks.

### Optional profile-guided CLI build

On Linux, install `llvm-tools-preview` for the pinned toolchain. The script builds an instrumented interpreter, runs training workloads and rebuilds the CLI with the collected profile. It defaults to `c-api`. Use `full` for both interfaces. Normal Cargo builds are unchanged.

```bash
rustup component add llvm-tools-preview
PGO_FEATURES=full bash tools/pgo.sh
```

The last line prints the executable path. Optional [JSON training](tests/thirdparty/README.md#pgo) requires verified third-party packages. Remeasure your own workloads because some programs can slow down.

## Reproduce checks

Use a built upstream Lua 5.5.1 tree and the matching test suite.

On Linux, `make check-api-matrix` tests the default Rust, C-only and dual API modes in sequence. It checks bytecode exchange with upstream Lua, dynamic modules and callback routing. Set `LUA_SRC` and use GNU ld. The release directory retains the dual build.

```sh
export LUA_SRC=/path/to/lua-5.5.1/src
export LUA_TESTS=/path/to/lua-5.5.1-tests
make check-api-matrix
make check
make check-native-only
make check-native-official
make check-native check-native-route check-native-cdylib
python3 -B tools/abi.py "$LUA_SRC" --strict
make official-all-private official-api-full official-layout official-gc
```

Run `make check-p0` separately for stress and recovery tests. The independent `make check-soak-day` requires 86,400 CPU seconds on one frozen build.

## Source

[CLI](src/cli) · [Value and opcode layouts](src/defs) · [Compiler and runtime](src/core) · [Libraries](src/libs) · [FFI](src/ffi) · [C API](src/c_api) · [Headers](src/c_api/include) · [C adapter](src/c_api/shim) · [Tests](tests) · [Tools](tools)

## License

rs-lua and its procedural macro crate `rs-lua-rust-macros` are licensed under the [MIT License](LICENSE).

The five headers in `src/c_api/include` come from Lua 5.5.1. See [lua.h](src/c_api/include/lua.h) for the upstream copyright and MIT license, and the [Lua manual](https://www.lua.org/manual/5.5/) for language and API semantics.
