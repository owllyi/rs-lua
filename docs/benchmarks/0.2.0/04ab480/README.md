# VM 快速路径退出原因 / Prefix exits

Linux x86-64, Rust 1.100.1, Lua 5.5.1. Diagnostic runs use vm-profile
(2a851c9). Normal timing binaries have no counters. The diagnostic build
disables some shortcuts, so do not interpret counts as CPU shares or as
an exact trace of release. Reproduce with make check-profile then run
from the verified LuaRocks directory:

```sh
python3 -B "$ROOT/tests/thirdparty/bench.py" --profile "$C" "$ROOT/target/diag/release/lua" --events
python3 -B "$ROOT/tests/thirdparty/bench.py" --profile "$C" "$ROOT/target/diag/release/lua" --pipeline
```

qx-events and qx-pipeline retain prefix stops and the new classifications.
For each opcode the reason totals must equal the recorded stops. Delta
subtracts a separately warmed process, so small variations are expected.
CallGuard groups open argument/result counts, slot bounds and top mismatch.
CallHost includes host functions for which the shortcut did not complete.
TailLua describes the operand before any callable metamethod resolution.

25 批 json.lua 流水线中，尾调用退出约 23,126 次，全部为 Lua 闭包。
12,900 次跳转退出全部向后。dkjson 则有 24,652 次普通 Lua 调用退出。
新用例交替调用两个闭包，500,003 次尾调用全部触发退出。
这些计数用于选取实验，无法单独确定耗时来源。

## Paired CPU time

qx-ckp compares ordinary full and PGO full to stock, 12 rounds, seed 842.
Ratios are medians of paired times. These are supplemental tests and do
not replace the v0.1.1 gate in the previous report.

| Case | Release/C | PGO/C |
|---|---:|---:|
| tail_switch | 2.496 | 2.262 |
| short_while | 1.159 | 1.072 |
| short_scans | 1.197 | 1.142 |
| coroutine | 1.181 | 1.029 |
| gc_inc | 1.380 | 1.174 |

## Trials against ordinary full

- qx1 (841) kept jumps in the entry prefix, polling interrupts and
  excluding reentry at zero. The 16 interrupt checks passed. Short while
  took 1.130× and short scans 1.176×. Reverted.
- qx2 (842, runtime file qx-qx2) zipped the source and destination ranges
  for tail arguments. Alternating calls took 1.031×. Reverted.
- qx3 (843) forces inlining of prepare. qx4 repeats the same binary
  with seed 844 and triples pipeline iterations. Tail switch ratios
  were 0.963 and 0.929. Short while ratios were 0.977 and 0.972.
  lua-cjson took 1.075× on the first run and 1.006× in the longer one.
  Kept in 89ae589 for the ordinary release improvement.

## 89ae589 验收 / Validation

qx3 and qxp main + pipe compare ordinary and PGO to ordinary v0.1.1
(seed 845). The official suite ran on a separate core during part of
the measurements. Both modes passed the regression check. Only 6/12
and 8/12 met the separate stock target. qxp.csv (846) and qxp-direct
compare to the previous full PGO build with the same training recipe.
PGO tail switch took 1.018× the previous time, 2.272× stock. The
ordinary improvement does not carry over to PGO. The next investigation
should separate frame publication and dispatch from argument movement.

三种接口测试分别通过 123、47、121 项。单核官方 all.lua 带 T 在 C 和
Rust 两端均通过。普通与 PGO 各通过 16 项中断和 36 项第三方库检查。
本轮没有复跑 Windows，未完成新构建的 24 CPU 小时长测。旧版时长不计入。
