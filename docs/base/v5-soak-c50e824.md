# V5 兼容性修复后的运行基线

提交 `c50e824753baf6d2993120ffebb898fdc41d1537`。Linux，Rust 1.100.1，普通 release，未使用 PGO。两次使用 cargo build --offline --locked --release --no-default-features --features MODE --bin lua。每次构建后独立保存候选与运行快照。

## 长测已按要求停止，未计入验收

停止前最后心跳为 full 第 269 轮（2455.845 CPU 秒）和 c-api 第 267 轮（2405.901 CPU 秒）。两次运行均主动中止，未产生完整验收结果。下述为历史启动记录。

|模式|CPU|首轮 CPU 秒|首轮 RSS KiB|二进制 SHA-256|
|---|---:|---:|---:|---|
|full|3|9.348373|3724|f7e8266658432d4b25688a8fced80255843bb37e116b651d76b682ac14b2f16d|
|c-api|4|9.442268|3712|08e36be11fce9b70746303c48af1a862c528fe4cac7b288ad73c399d001a31d7|

每个模式使用独立目录 `target/soak.c50e824.MODE`，其中 commit、sha256 和 scripts 记录版本与摘要。运行快照使用 nice 15，参数为 `-E tests/soak.lua 86400`。首轮均完成两种 GC 的各 100000 次终结。日志位于各自的 day.log，运行目录不进 Git。候选文件分别是 /tmp/v5-lua40 与 /tmp/v5-c-api40。按模式核对 scripts 和 sha256，再执行 tools/verify_soak.py 对照该模式的候选文件。不能把两次时长相加，进程中断后须另起目录重新计时。

## 双接口动态指令复测

按 V5 第 10 节的深度差分测量，每层 369.159125 和 369.12845，均高于 200。四条路径与兼容性修复前一致。指令计数不能代表耗时已达标。以下为原始计数和路径摘要。

```text
luac 274d7c27efb1d4986a30806eaa6d3354333dc0741a46a3673a50b1fe8325d041
depth4.lc 1e0403a6b5e51ec63cb2ad7802181b6fd7b55a22701c28cfd3adc4d066267615
depth8.lc 83781be031ea474b79cef9754b5e18ec836ced3695d11a32c658054cfd12397b
host v5-lua40 f7e8266658432d4b25688a8fced80255843bb37e116b651d76b682ac14b2f16d
batch 1 {(4, 1000): 3352648, (4, 11000): 28578314, (8, 1000): 4857189, (8, 11000): 44849220} Ir/layer 369.159125
class {'move_address': 123.0, 'other': 68.0001, 'conditional': 62.0, 'compare': 59.0, 'stack': 46.0001, 'transfer': 11.0}
function {'rs_lua::core::lvm::runtime::execute::luaV_execute': 289.0, 'rs_lua::core::ldo::prepare::<false>': 80.0001}
residual 0.159025
paths including next dispatch {'MOVE': 38, 'RETURN1': 105, 'CALL': 184, 'GETUPVAL': 42}
batch 2 {(4, 1000): 3353376, (4, 11000): 28581419, (8, 1000): 4856033, (8, 11000): 44849214} Ir/layer 369.12845
class {'move_address': 123.0, 'other': 68.0, 'conditional': 62.0, 'compare': 59.0, 'stack': 46.0, 'transfer': 11.0}
function {'rs_lua::core::lvm::runtime::execute::luaV_execute': 289.0, 'rs_lua::core::ldo::prepare::<false>': 80.0001}
residual 0.1284
paths including next dispatch {'MOVE': 38, 'RETURN1': 105, 'CALL': 184, 'GETUPVAL': 42}
```
