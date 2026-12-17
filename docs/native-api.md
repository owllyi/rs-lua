# 原生 Rust 接口

适用于 Rust 1.100.1 和 Lua 5.5.1。这个接口通过 Cargo 默认特性 `rust-api` 启用，与 CLI、C 库共享解释器、对象和回收器。仅启用 `rust-api` 或 `rust-macros` 时，项目不编译或链接 C 适配层。宿主仍需要系统链接器以及 libc、libm 等平台库。关闭特性时，GC 根集合及对应的标记路径均不编译。

在仓库根目录运行 `cargo run --locked --example native_stream` 即可体验双向调用。[Rust 宿主](../examples/native_stream.rs) 注册对象和模块，[Lua 脚本](../examples/native_stream.lua) 用 `require` 加载模块并逐个请求站点读数。每次挂起后，宿主提供下一个读数。脚本返回读数个数、限幅后的合计和被限幅的个数，输出为 `Returned((3, 121, 1))`。

## 选择构建模式

仅 Native 时，标准库直接注册 Rust 函数。模块通过 `Lua::module` 预注册，或者由 `require` 从 `package.path` 读取 Lua 文件。没有 C 模块搜索器、`package.loadlib` 或 `package.cpath`。仍可访问 io、os、debug，不能把该模式用作安全沙箱。

需要已有动态库的应用必须显式开启 `c-api`，例如 `features = ["full"]`。需要过程宏时可写 `features = ["full", "rust-macros"]`。Cargo 特性会合并，可用 `cargo tree -e features -i rs-lua` 检查下游项目的特性来源。

在本仓库的相邻目录创建独立 Rust 程序时可写成下面的依赖。

```toml
[dependencies]
rs-lua = { path = "../rs-lua" }
```

```rust
use rs_lua::rust_api::{Lua, Result};

fn main() -> Result<()> {
    let mut lua = Lua::new()?;
    let add = lua.load_named("@add.lua", "local a,b = ...; return a + b")?;
    assert_eq!(add.call::<i64>(&mut lua, (20, 22))?, 42);

    let cfg = lua.create_table()?;
    cfg.set(&mut lua, "retries", 3)?;
    lua.set_global("cfg", &cfg)?;
    lua.exec("cfg.retries = cfg.retries + 1")?;
    assert_eq!(cfg.get::<u8>(&mut lua, "retries")?, 4);
    Ok(())
}
```

## 调用与转换

- `Lua` 独占一个 VM，线程不共享。默认开启全部标准库。使用 `Lua::with_libraries(Libraries::BASE | Libraries::MATH)` 限定库。选择标准库无法构成安全沙箱，只运行可信 Lua 和可信动态库。
- `load` 和 `load_named` 只加载文本，返回可重用函数。`eval_with` 接收变参，`exec` 忽略返回值。函数调用和表的元方法遇到异常返回 `Error`。用 `object()` 读取原始 Lua 错误对象。
- `String` 严格检查 UTF-8。`LuaBytes` 保留全部字节。`bool` 只接受布尔值。整数必须在目标类型范围内并且没有小数部分。浮点数转整数不接受无穷大或 NaN。转换为 f64 时大整数可能失去精度。
- `Option<T>` 的 None 表示 nil。`()` 表示零个值，元组支持 1 到 12 个值。`MultiValue` 保留任意数量的值和尾随 nil。期望值过多时按 Lua 规则补 nil，不需要的返回值会被忽略。
- `Vec<T>` 表示从 1 开始且没有空洞的数组。`HashMap` 会检查转换后的重复键。集合转换拒绝 nil 元素、循环和超过 64 层的嵌套。需要保留图结构时使用 `LuaTable`。
- `get` 和 `set` 遵守元方法。`raw_get` 和 `raw_set` 直接读写。`get_global` 和 `set_global` 对全局表执行原始读写。`raw_len` 返回数组边界。`pairs` 返回调用当时的键值快照。

### 加载模块和调用成员

```rust
use rs_lua::rust_api::{Lua, LuaTable, Result};

fn main() -> Result<()> {
    let mut lua = Lua::new()?;
    let math = lua.require::<LuaTable>("math")?;
    assert_eq!(math.call_function::<f64>(&mut lua, "sqrt", 81)?, 9.0);
    let t = lua.eval::<LuaTable>(
        "return {20,22, sum=function(self) return self[1]+self[2] end}",
    )?;
    assert_eq!(t.call_method::<i64>(&mut lua, "sum", ())?, 42);
    assert_eq!(t.length::<usize>(&mut lua)?, 2);
    Ok(())
}
```

`Lua::require` 和回调里的 `Context::require` 调用当前全局的 `require`。标准加载器首次命中预加载模块时返回模块和 `:preload:`，缓存命中只返回模块。需要区分返回值个数时用 `MultiValue`。如果 Lua 代码替换了加载器，Rust 调用也会使用替换后的版本。

`call_function` 等价于 `t[key](...)`。`call_method` 先查一次成员，再将表或用户数据作为第一个参数传入，等价于 Lua 的冒号调用。两者均支持 `__index` 和可调用对象的 `__call`。参数转换可能重入 VM，方法在转换前已确定且受 GC 保护。若函数不会被替换，提前用 `get::<LuaFunction>` 保存句柄可省去反复查找。

表和用户数据的 `length` 遵循 Lua 的 `#` 语义。`__len` 可以返回任意类型，不确定时用 `length::<Value>`。要忽略表的元方法则用 `raw_len`。以上调用是同步的，不能从中挂起。需要挂起时使用下文的协程接口。

## 生命周期与资源

宿主持有的表、函数、线程、用户数据通过 VM 私有根集合存活，Lua 的 debug.getregistry 不能篡改这些槽。句柄校验所属 VM、槽号及代数。克隆句柄共享一个根，最后一份释放时撤销该根。弱句柄只跟踪同一个 Rust 句柄，不跟踪 Lua 侧是否另有引用。销毁 VM 会使全部外部句柄失效。

`with_options` 和 `set_memory_limit` 控制 VM 分配器。用 `used_memory` 查看该分配器当前占用。Rust 集合、转换产生的副本、编译器临时对象及扩展自行申请的内存不在此配额内。

运行 `cargo test --locked --features rust-api --test native` 和 `cargo test --locked --features rust-api --doc` 验证本节接口。

## 注册函数和模块

```rust
use rs_lua::rust_api::{Lua, Result};
fn add(a: i64, b: i64) -> i64 { a.wrapping_add(b) }

fn main() -> Result<()> {
    let mut lua = Lua::new()?;
    lua.module("mymath")?
        .function("add", add)?
        .function("minmax", |a: i64, b: i64| (a.min(b), a.max(b)))?
        .constant("PI", std::f64::consts::PI)?
        .register()?;
    lua.exec(r#"
        local m = require("mymath")
        local lo,hi = m.minmax(30,10)
        assert(lo == 10 and hi == 30 and m.add(20,22) == 42)
        assert(require("mymath") == m)
    "#)?;
    Ok(())
}
```

模块先收集并检查各项，再用一次原始写入发布加载器。重复字段、空名、NUL、nil 常量、同名 preload 和已加载模块均报错。`require` 首次创建导出表，清除缓存后再次加载得到新表。表内的函数和常量引用保持身份。只需要私有表时用 `build()`，不要求启用 package。

- 普通函数支持 0 到 12 个位置参数。需要调用 Lua 时用 `function_with` 或 `Lua::create_function`，闭包签名为 `|cx: &mut Context<'_>, args: A| -> Result<R>`。
- 模块导出的回调在首次调用和每次恢复时都保留注册名称。参数转换错误会给出导出名、参数序号、期望类型和实际类型。Lua 抛出的错误对象仍按原身份传递。
- 带可变捕获的闭包用 `function_mut` 或 `create_function_mut`。执行期间再次进入同一闭包会得到错误。
- 变参或底层处理用 `raw_function` 或 `create_raw_function`。输入视图按 1 起始读取，写入器只能追加。参数以索引定位，扩栈和 GC 后仍可访问。失败会丢弃部分结果，已有 Lua 错误对象按原身份传播。
- 同步回调禁止跨越 Rust 活动栈帧挂起。用 Result 报告业务错误。测试及 `--profile native-release` 采用展开策略，捕获的 panic 向 Lua 报告统一错误。默认发行配置仍是 panic=abort，panic 会终止进程。下游 Cargo 项目通过根清单控制自己的 panic 策略。
- Rust 回调使用 VM 管理的零上值闭包，私有字段保存 Rust 调用环境。分派时直接执行 Rust 函数，保留调用、返回、尾调用、错误及调试钩子。C 侧 `lua_iscfunction` 为真，`lua_tocfunction` 返回一个通用 C 入口。只复制该地址无法复制 Rust 环境，调用会得到明确错误。跨语言传递必须保留原闭包，可用 Lua 表、注册表或 C 上值持有。

闭包若持有强句柄，而对应 Lua 对象又指回闭包，二者可能一直存活到虚拟机关闭。可以用 `downgrade()` 破除这类环，或显式释放引用。模块卸载时同时清除 `package.loaded[name]` 及 `package.preload[name]`，并释放其他引用。

用 `cargo test --locked --features rust-api --test native_callbacks` 复验回调。在 Linux 上用 `sh tests/native_ffi.sh target/release/lua` 让官方 Lua、rs-lua 和原生 Rust 宿主加载同一个 C 动态库。下游可执行文件需要链接器选项 `-Wl,--export-dynamic-symbol=lua*` 让未链接独立运行时的扩展可以解析 Lua 符号。

## 注册 Rust 对象

```rust
use rs_lua::rust_api::{Lua, Result, LuaUserData};

struct Player { name: String, hp: i64 }
impl Player {
    fn damage(&mut self, n: i64) {
        self.hp = self.hp.saturating_sub(n.max(0)).max(0);
    }
    fn alive(&self) -> bool { self.hp > 0 }
}

fn main() -> Result<()> {
    let mut lua = Lua::new()?;
    lua.class::<Player>("Player")?
        .constructor(|name: String| Player { name, hp: 100 })?
        .field("name", |p| p.name.clone())?
        .field("hp", |p| p.hp)?
        .method_mut("damage", Player::damage)?
        .method("alive", Player::alive)?
        .register()?;
    let p: LuaUserData = lua.eval(r#"
        local p = Player.new("Louis")
        p:damage(30)
        assert(p.name == "Louis" and p.hp == 70 and p:alive())
        return p
    "#)?;
    assert_eq!(p.with::<Player, _>(&mut lua, |p| p.hp)?, 70);
    assert!(p.close(&mut lua)?);
    Ok(())
}
```

`register()` 将类表写入空闲的全局名，`build()` 生成私有类表。可出错构造器用 `try_constructor`。需要访问 Lua 时用 `constructor_with`、`method_with` 或 `method_mut_with`。字段只读，方法使用 Lua 的冒号语法。单纯保存不向 Lua 提供方法的 Rust 对象可用 `create_userdata`。

每个实例使用 full userdata。Rust 载荷由内部字段持有，不在 C 可写的用户数据区。实例同时校验所属 VM、类身份和实际 Rust 类型。即使两个类都暴露同一 Rust 类型，替换元表也不能取得另一个类的访问权。

`with` 允许多个读者，`with_mut` 需要独占借用。方法回调再次进入 Lua 时，冲突访问返回可由 pcall 捕获的错误。宿主可以用 `take::<T>` 取走所有权。取走或关闭后的实例不能再用于访问载荷。类实例支持 Lua 的 `<close>`。显式关闭、终结器和虚拟机清理共用同一个可清空的所有权槽，因此对象只会析构一次。移除终结器后由回收器在释放存储时收尾。请避免在析构过程中 panic，尤其是采用 panic=abort 的宿主。

运行 `cargo test --locked --features rust-api --test native_userdata` 复验。另有编译失败示例，防止将借用的 Rust 字段带出访问闭包。

## 协程

```rust
use rs_lua::rust_api::{Lua, Result, Resume};

fn main() -> Result<()> {
    let mut lua = Lua::new()?;
    let worker = lua.load("local a = ...; local b = coroutine.yield(a+1); return b*2")?;
    let thread = worker.thread(&mut lua)?;
    assert_eq!(thread.resume::<i64>(&mut lua, 20)?, Resume::Yielded(21));
    lua.collect_garbage();
    assert_eq!(thread.resume::<i64>(&mut lua, 21)?, Resume::Returned(42));
    Ok(())
}
```

`Lua::create_thread` 和 `LuaFunction::thread` 复用普通 Lua 协程。Lua 与 Rust 可以交替恢复同一个线程。状态区分未启动、挂起、正在执行、等待子协程返回、正常完成和异常退出。参数转换完毕会再次确认线程仍然可恢复。返回值转换失败会消耗这次结果，下一次恢复继续运行。

`cancel` 和 `close` 执行挂起的关闭方法。异常退出的线程保留错误对象供关闭方法使用。需要确定性清理时请主动关闭。只丢弃 Rust 句柄可能仍有其他 Lua 引用，垃圾回收也不能代替协程关闭。同步 Rust 回调可以恢复其他线程，但不能跨越自己的 Rust 调用帧挂起或自我关闭，尝试时得到可捕获的错误。

用 `cargo test --locked --features rust-api --test native_threads` 复验。

### Rust 回调主动挂起

`create_resumable` 让 Lua 调用 Rust 时可以交回控制权。下面的回调先返回一个提问，收到新的整数后再给出最终结果。用 `Step<Y, R>` 分别声明挂起值与完成值。两者同型时可简写为 `Step<T>`。

```rust
use rs_lua::rust_api::{Lua, Resume, Result, Step};

fn main() -> Result<()> {
    let mut lua = Lua::new()?;
    let ask = lua.create_resumable(|_, x: i64| {
        Ok(Step::yield_with("还要加多少", move |_, y: i64| {
            Ok(Step::done(x + y))
        }))
    })?;
    let task = ask.thread(&mut lua)?;
    assert_eq!(task.resume::<String>(&mut lua, 40)?,
               Resume::Yielded("还要加多少".into()));
    assert_eq!(task.resume::<i64>(&mut lua, 2)?, Resume::Returned(42));
    Ok(())
}
```

模块可用 `.resumable_function("ask", ...)` 注册同类函数。每次调用有独立状态。恢复可以来自 Rust 的 `LuaThread::resume`、Lua 的 `coroutine.resume` 或 C 宿主的 `lua_resume`。Lua 的 `pcall` 和 C 的 `lua_pcallk` 均能捕获恢复后抛出的错误。

对于每次恢复都执行同一操作的回调，用 `Step::yield_with_mut` 保存一个 `FnMut`，避免每次重新分配闭包。下面的回调挂起两次，第二次收到输入后返回结果。

```rust
use rs_lua::rust_api::{Lua, Resume, Result, Step};

fn main() -> Result<()> {
    let mut lua = Lua::new()?;
    let twice = lua.create_resumable(|_, (): ()| {
        let mut left = 2;
        Ok(Step::yield_with_mut(0_i64, move |_, x: i64| {
            left -= 1;
            Ok(if left == 0 { Resume::Returned(x + 1) }
               else { Resume::Yielded(x + 1) })
        }))
    })?;
    let t = twice.thread(&mut lua)?;
    assert_eq!(t.resume::<i64>(&mut lua, ())?, Resume::Yielded(0));
    assert_eq!(t.resume::<i64>(&mut lua, 10)?, Resume::Yielded(11));
    assert_eq!(t.resume::<i64>(&mut lua, 41)?, Resume::Returned(42));
    Ok(())
}
```

- **保存的数据**由 `'static` 闭包拥有。`yield_with` 使用 `FnOnce`，可在不同步骤选择不同的输入类型。`yield_with_mut` 的每次输入类型相同，返回 `Resume<Y, R>` 决定继续挂起或结束。两种形式都支持元组和 `MultiValue`。普通 Rust 局部变量会在挂起前退出作用域，不能保留对栈或 `Context` 的借用。跨步骤需要的 Lua 对象请显式捕获句柄。捕获自身协程时使用弱句柄或保证显式关闭，以免形成引用环。
- **恢复和释放**在调用下一步前先取出旧闭包。转换失败、主动关闭、放弃后被回收、VM 销毁都释放未执行的闭包。仅主动关闭能保证当场执行 Lua 的 `__close`。一次性闭包可以返回新的 `Step::yield_with` 或切换到重复模式。重复模式下仅在 `Resume::Yielded` 时把同一个闭包放回协程。
- **调用限制**与 Lua 一致。主线程或不能挂起的同步调用中，`Step::done` 可以正常返回，尝试挂起会产生可捕获的运行错误。Rust 回调退出并释放本次借用后，虚拟机才记录挂起状态。这里没有线程调度器或异步执行器。
- **开销**包括保存闭包所需的 Rust 堆分配和捕获的持久句柄。零大小闭包可免分配。Rust 自有分配独立于 `Lua::set_memory_limit`。不开启 `rust-api` 时，协程结构中不包含 Rust 续调。

用 `cargo test --locked --features rust-api --test native_resumable` 验证生命周期及错误路径。`make check-native` 还会用同一份 C 扩展检查续调状态、错误对象身份和多返回值。

## 调用期间直接读写

只需要本次调用中的结果时，可以用 `call_scoped`。下面的代码读写二进制 Lua 字符串，无须为输入或输出创建临时 Rust 字节数组。

```rust
use rs_lua::rust_api::{Lua, Result};
fn main() -> Result<()> {
    let mut lua = Lua::new()?;
    let echo = lua.load("return ...")?;
    let length = echo.call_scoped(
        &mut lua,
        |out| out.push_bytes(b"a\0b"),
        |args| args.with_bytes(1, |s| s.len()),
    )?;
    assert_eq!(length, 3);
    Ok(())
}
```

`with_bytes` 在闭包执行期间建立临时根。Lua 调试钩子改写源参数并触发收集时，原始字节仍有效。Rust 类型系统禁止把切片带出闭包。表身份可以用 `same_table` 比较。原生回调可用 `out.push_argument(args, 1)` 直接转发原值，读写视图必须属于同一个 Lua 线程。需要跨调用保存数据时，用 `LuaBytes` 或持久句柄。

`cargo test --locked --features rust-api --test native_scoped` 覆盖调试改写、强制收集、异线程拒绝和长字符串压力。`tests/native_soak.sh` 额外检验长时间复用同一 VM 的重入、紧急回收、恢复、关闭及析构计数。其时长是墙钟时间，记录每段线程 CPU 时间，不计入 CLI 的 24 CPU 小时验收。

## 原生接口长测与复验

用以下命令在 Linux 64 位环境中连续运行 6 小时，每 60 秒记录一段。每次指定一个新目录。短跑可以把时长和分段参数同时改为 `7 2`，以覆盖最后一段不足 2 秒的情形。

```sh
cargo build --locked --profile native-release --features rust-api --lib
sh tests/record_native_soak.sh target/native-release/librs_lua.rlib 21600 60 target/native-soak-6h
python3 -B tools/verify_native_soak.py target/native-soak-6h 21600 60 \
  --candidate target/native-release/librs_lua.rlib
python3 -B tools/test_verify_native_soak.py
```

记录器在开始前保存实际使用的 Rust 库和测试程序，后续构建可以继续写原来的 `target` 目录。测试按实际经过的时间计时，另记进程 CPU 时间。命令传入 `--candidate` 时，复验还会核对指定文件是否与受测库完全一致。保留长测目录即可独立复验历史结果，此时省略该选项。

每段交替使用增量和分代回收，保持同一个 VM 运行，并另建一个 VM 验证关闭后句柄失效。测试按每 64 轮一次的频率限制内存，确认新建协程和恢复协程都能报告内存错误，撤销限制后继续调用原模块。每段完整回收后检查用户数据、回调和续调对象的创建与释放数。最后一次关闭 VM 也必须成功退出。报告给出回收后 VM 占用和进程 RSS 的观测范围。计数平衡只覆盖这些受监测对象，仍需将实际占用趋势与内存检查工具的结果一并评估。

## 原生接口性能复测

Linux 下用以下命令分开测量两种方向的调用。把 CPU 编号改为本机允许的空闲核，输出文件必须尚未存在。LUA_SRC 指向已构建静态库的官方 Lua 5.5.1 src 目录。

```sh
cargo build --locked --profile native-release --features rust-api,c-api --lib
python3 tools/native_bench.py "$LUA_SRC" target/native-release/librs_lua.rlib \
   --cpu 4 --output native.jsonl --pairs 10 --calls 150000 --warm 12500
```

- Lua 调宿主时，同一个 rs-lua 实例执行同一份循环，分别调用 C 动态库、类型化 Rust 闭包和原生读写视图。官方解释器使用同一个 C 动态库。
- 宿主调 Lua 时，每轮调用已加载的同一段源码，使用一次受保护调用。分开测量 C 栈接口、Rust 持有返回值以及只在调用中读取返回值。比较表时校验对象身份，比较字符串时校验全部字节。
- 五种跨语言负载和一组表成员调用轮换，计时采用线程 CPU 时间。每组正反顺序的耗时比取几何平均，再取各组中位数。跨语言相对值以同一 rs-lua 运行时的 C 接口为分母。官方 C 解释器另报绝对耗时，跨运行时比较须包含解释器本身的代价。
- 表成员负载单独比较每次调用时查找成员的两种写法。点调用和冒号调用分别以逐次 `get::<LuaFunction>` 再 `call` 为分母。额外测量提前保存的函数句柄。预热后直接成员调用的整数用例须无 Rust 堆分配。
- 单独构建分配计数程序，校验返回值校验和、Rust 堆分配和重分配次数、Rust 及 VM 净留存字节。预热后数值与作用域路径须无 Rust 堆分配。VM 净留存为零不能证明 Lua 分配器从未分配。该项微基准不代表所有用户脚本。

`Arguments::integer`、`number`、`boolean` 与 `Results::push_integer`、`push_number`、`push_boolean` 提供同样的范围和类型检查。普通整数、浮点数和布尔值的泛型参数与返回值也直接使用这些栈转换，应用无需为了数值性能改成手写参数索引。向调用传入 `&str` 或 `&String` 时直接写入 Lua 字符串，读取持有所有权的 Rust 字符串仍需复制。

Rust 的 `LuaThread::resume` 是独立的错误接收边界。所调用的 C 扩展若在同一 VM 内的无保护兄弟线程上抛错，宿主收到带原始错误对象的 `Error`，中间层不执行续调。显式关闭失败的目标协程才运行它的待关闭方法。混合调用由 `tests/native_ffi.sh` 覆盖。

### 回调挂起的计时方法

```sh
cargo build --release --locked --no-default-features --features c-api --lib
cargo build --profile native-release --locked --features rust-api,c-api --lib
python3 tools/native_steps.py "$LUA_SRC" steps.csv --cpu 4 --calls 400000
```

五条路径分别是官方 Lua 的 C 宿主和 C 续调、rs-lua 的同一 C 宿主和 C 续调、Rust 宿主加载同一 C 续调模块、Rust 宿主使用一次性步骤、Rust 宿主复用可变步骤。先预热再遍历 120 种运行顺序。每次运行校验同一数列的累计值，报告每次恢复的进程 CPU 时间和配对耗时比中位数。跨宿主比较还包含构建配置、参数转换、入口保护等差异。测量反复挂起时节省的分配成本，应看同一 Rust 程序内的 `repeated/native`。

## 字节码互操作

`LuaFunction::dump` 与 `string.dump` 一致，只序列化 Lua 函数的原型树。传入 true 去掉调试信息。不会保存闭包当前捕获的值，也不能序列化 Rust 或 C 函数。新加载函数的第一个上值由新 VM 的全局环境初始化。和 Lua 自身一样，嵌套函数的第一个上值未必原本就是环境。

```rust
use rs_lua::rust_api::{Lua, Result};
fn main() -> Result<()> {
    let mut first = Lua::new()?;
    let f = first.load_named("@double.lua", "return (...) * 2")?;
    let chunk = f.dump(&mut first, false)?;
    drop(first);
    let mut second = Lua::new()?;
    let run = second.load_bytecode(&chunk)?;
    drop(chunk);
    assert_eq!(run.call::<i64>(&mut second, 21)?, 42);
    Ok(())
}
```

`Bytecode::as_bytes` 借用完整字节，`into_bytes` 取出所有权。加载会复制所需数据，加载后可立即释放原文件或缓冲区。对来自外部的文件，只有在宿主能保证内容是可信、未篡改且布局一致的 Lua 5.5.1 编译器输出时，才能用 `unsafe Bytecode::from_trusted_bytes` 导入。结构解码不能验证指令、寄存器和所有控制流约束。默认文本加载不会自动启用二进制模式。

使用 `LUA_SRC=/path/to/lua-5.5.1/src make check-native` 运行原生 API 集成测试、示例和编译失败检查，同时对照官方解释器的动态库加载和完整、精简两种字节码。此目标要求已构建官方解释器。仅运行 Cargo 默认测试时，依赖外部参考解释器的字节码对照明确标为忽略。

## 可选的模块注册宏

在依赖中启用 `features = ["rust-macros"]`。它会同时启用 `rust-api`，唯一新增的依赖是仓库内的过程宏包，使用编译器自带的 `proc_macro`。默认构建和单独启用 `rust-api` 时不编译这个包。

```rust
use rs_lua::rust_api::{Lua, Result, lua_module};

#[lua_module]
mod mymath {
    #[lua_function]
    fn add(a: i64, b: i64) -> i64 { a.wrapping_add(b) }

    #[lua_constant]
    const VERSION: &str = "1.0";
}

fn main() -> Result<()> {
    let mut lua = Lua::new()?;
    lua.register_module(mymath::module)?;
    lua.exec("local m = require('mymath'); assert(m.add(20,22)==42 and m.VERSION=='1.0')")?;
    Ok(())
}
```

- 标记直接写在内联模块里的普通 `fn` 和 `const` 上。不带标记的函数仍是 Rust 辅助函数。生成的注册函数名为 `module`，请为它保留这个名称。
- 可用 `#[lua_module(name = "game.math")]` 改模块名，用 `#[lua_function(name = "sum")]` 或 `#[lua_constant(name = "version")]` 改字段名。Rust 原始标识符会去掉 r# 前缀。Cargo 重命名依赖时使用 `#[lua_module(crate = engine)]` 对应外部包别名 engine。
- 支持直接的 `#[cfg(...)]` 条件。若导出项由其他宏生成、需要闭包捕获或需要直接读写调用栈，请用手写构建器。手写和宏注册共用一个发布路径，选择任一写法即可。
- `Lua::register_module` 和 `Context::register_module` 也接受普通函数或闭包。专门测试命令为 `cargo test --locked --features rust-macros --test native_macros` 和 `cargo test --locked --features rust-macros --doc`。

## 对照同一业务模块的三种写法

[帧解码示例](../tools/native_workload.rs) 在一个宿主内分别使用手工注册、属性宏注册和栈视图。前两种把参数转成拥有所有权的 `LuaBytes`，适合保存输入。第三种在 `args.with_bytes` 内借用输入，输出用 `push_integer` 写入。三种写法共用同一个解码函数。借用只在闭包内有效，解码完成后再写栈。

[Lua 程序](../tests/native_workload.lua) 每批处理 256 帧小端二进制数据，按 16 个传感器汇总和、峰值，经过协程交接后计算摘要。计时前逐帧核对结果。计时后由 Python 独立核对所有分组和摘要。Linux 复测命令如下，选择允许绑定的 CPU 和尚不存在的输出路径。

```sh
make build
python3 tools/native_workload.py "$LUA_SRC/lua" target/release/lua \
  --cpu 4 --pairs 12 --batches 800 --output target/frames.jsonl
```

每组依次轮换六种执行方式，再逆序执行一次，报告正反两次耗时比的几何平均数在各组的中位数。计时覆盖整段 Lua 运算、分配、协程和模块调用，排除初始化、输入生成、预热和验证。每个样本在新进程中读取线程 CPU 时钟。输出首行记录编译器和各二进制文件摘要。

- `manual/host_c`、`macro/host_c`、`scoped/host_c` 在同一个启用 `rust-macros` 的宿主内对比 [C 模块](../tests/c/native_workload.c)。`macro/manual` 单独衡量注册方式的影响。
- `cli_c/official_c` 比较默认发布版和官方解释器，两者加载同一个 C 动态库。`host_c/cli_c` 比较宿主和默认发布版。
- 比值小于 1 代表分子耗时更少。端到端比值包含解释器执行时间，不能视作单次跨语言调用成本。

## 让一个 Rust 动态库兼容两个解释器

如果模块要同时供官方 Lua 和 rs-lua 使用，可以按 [Linux 示例](../tests/native_cdylib/module.rs) 生成 `cdylib`，导出 `luaopen_limitrust`，通过 Lua 5.5.1 C ABI 和宿主交互。`require("limitrust")` 返回一个整数限幅函数，第二个结果表示输入是否超出区间。该示例假设默认的 64 位 `lua_Integer` 配置，库内不再链接第二套 VM。

- [C 包装函数](../tests/native_cdylib/shim.c) 在进入 Rust 计算函数前检查参数和区间，错误由 Lua 的保护调用处理。Rust 只注册零上值函数，读取已验证的整数，写入整数和布尔值。不能把可能调用元方法、分配失败或触发 Lua 错误跳转的操作随意放进 Rust 活动栈帧。Rust 的 panic 也不能越过该 ABI。
- 在 Linux 运行 `LUA_SRC=/path/to/lua-5.5.1/src make check-native-cdylib`。同一个 Rust 动态库和同算法 C 动态库分别由官方 Lua、rs-lua CLI 和 Rust 宿主加载。验收覆盖加载来源、缓存、极值、双返回、参数错误、GC 后调用和异常恢复。短测试只验证行为。
- 更长的测量可在上述构建后运行下面的命令。每组交替以 C 或 Rust 模块开始，执行四批，分母始终取同一进程中的 C 模块。计时覆盖 Lua 循环、参数检查、两个返回值和校验，无法单独推算 Rust 函数体的成本。

```sh
python3 -B tests/native_cdylib/run.py "$LUA_SRC/lua" target/release/lua \
  target/native-release/librs_lua.rlib --cpu 4 --pairs 24 --calls 400000
```
