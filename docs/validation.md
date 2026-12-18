# 同一状态下的原版 all.lua 和私有 T

本次使用 Rust 1.100.1、Linux x86-64、官方 Lua 5.5.1 源码及测试包，分别构建带测试驱动的 C 和 Rust 临时解释器。两端都从未经修改的 all.lua 进入并通过。没有启用 `_soft`、`_port`、`_U` 或 PID 优先改写，没有跳过 files.lua:810。下列命令在支持原版 libc 行为的机器上可省略两个环境变量。

```sh
export LUA_SRC=/path/to/lua-5.5.1/src
export LUA_TESTS=/path/to/lua-5.5.1-tests
export BOOKWORM_ROOT=/path/to/extracted-debian-12-amd64
export PATCHELF=/path/to/patchelf
make official-all-private
```

本机系统 libc 对找不到命令时的 errno 处理会使原版 C 和 Rust 同在 files.lua 第 810 行失败。复验时在临时目录使用 Debian 12 已解出的 libc6、libreadline8 和 libtinfo6，限定临时解释器只动态导出以 lua 开头的符号。项目发布文件和系统库均未修改。原脚本 main.lua:584 存在子进程打印 15 与 shell 打印 PID 的竞态，早期两端都曾失败。复验未改脚本，两套独立工作目录均得到同一次运行的两个 PASS。

验收程序核对 28 个 FILE 标记的顺序、直接执行的 strings.lua 和 literals.lua 标记、T 所需内存和 GC 分支、非阻塞写失败、终态和退出码。遇到 tests not performed 提示则失败。heavy.lua 在官方 all.lua 之外，另用 `make check-heavy` 验证。

驱动使用经摘要核对的 ltests.c 中实际使用的部分、官方调试分配器和项目私有探针。T.listcode 从实际转储读取指令，T.checkmemory 在两端分别检查自身对象图。测试配置使用 68,000 个栈槽上限并将 global 视为保留词。测试覆盖该套件调用的 T 分支，不承诺能把任意依赖 C 内部结构的 ltests 插件原样链接到 Rust。

## Linux 本地验证

设置上面的 LUA_SRC 和 LUA_TESTS 后，可分别运行以下目标。

- `make check-api-matrix` 检查三种接口配置及跨运行时交互。
- `make official-cross` 对每个已审核的脚本分别比较保留和去除调试信息的字节码。两端编译结果须逐字节一致，交给对方加载并重新导出后也须保持一致。执行阶段按脚本选择一种格式，双向运行并与官方源码执行的归一化输出比较。
- `make check-p0` 运行稳定性检查，包含长时间协程测试。
- `make check-full-thread-storage` 单独检查双接口构建的协程分配、挂起、恢复和释放。在 Linux x86-64 上，官方 Lua 与仅启用 C API 的线程块均为 216 字节，双接口构建包含 Rust 续调状态，线程块为 240 字节。三者的初始栈均为 720 字节。自定义分配器可以观察到这个差异。
- `make check-soak-day` 单独运行长测。请预留足够的 CPU 时间和日志空间。
