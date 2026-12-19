# 字段访问与短键查找 / Record access and short keys

新增计数只在 vm-profile 模式启用。两项优化均已撤回。普通版字段写入耗时约为 C Lua 的两倍，将投影逻辑放入函数还有额外开销。各用例包含不同的循环控制与算术，不能把时间差直接归因于单条指令。

Linux x86-64, Rust 1.100.1, Lua 5.5.1. Timings reuse full release and PGO
binaries from 5a1aec8 with ordinary v0.1.1 as before. Only the diagnostic
build gained counters. Median of 12 paired CPU time ratios to stock Lua.
Seed 751 for both modes. The initial PGO run overlapped compilation.
Seed 754 repeats PGO after compilation. A separate soak was active.

| Workload | Release / C | PGO / C | PGO repeat / C |
|---|---:|---:|---:|
| field_read | 1.554 | 1.528 | 1.649 |
| field_write | 2.027 | 1.936 | 1.931 |
| field_inline | 1.839 | 1.656 | 1.857 |
| field_calls | 2.106 | 2.366 | 2.256 |
| accessors | 1.413 | 1.622 | 1.435 |

No case triggered the v0.1.1 regression rule. All five exceed 1.10 times C.
The inline and called projections return the same checksum as field_read.
The loops include arithmetic and indexing, so the difference cannot isolate
one opcode.

## 未合入的实验 / Discarded trials

- insertion.csv (752) disables inlining of insert_short_home. Against the
  previous ordinary build, field_write took 0.957× and mixed_alloc 1.116×.
- copy.csv (753) forwards a register read to an adjacent field or array store.
  The paired ratios for field_inline and field_calls were 1.025 and 1.030.

## JSON 诊断 / JSON diagnostics

每组统计 12 个独立进程的中位数，含初始化、预热和 25 次流水线执行。短键查找覆盖读写。计数无法直接说明 CPU 占比。

| Codec | ShortLookup | ShortLink |
|---|---:|---:|
| dkjson | 61,832 | 11,138 |
| json.lua | 668,886 | 123,148.5 |
| lunajson | 53,408.5 | 11,838.5 |
| lua-cjson | 30,353 | 8,669 |

Full-process medians include setup, warmup and 25 iterations.
ShortLookup counts findshort calls including writes. ShortProbe counts
nodes inspected and ShortLink counts chain edges followed. ShortHit counts
successful searches. ShortInsert and ShortUpdate only cover the two
instrumented fast paths. Counts vary with hash seeds and do not measure
CPU shares. Next isolate repeated short-key reads in json.lua.

From the verified package directory, set ROOT to the repository path and
LUA to the stock executable. Build the diagnostic CLI with make check-profile.

```bash
for i in $(seq 1 12); do
  python3 -B "$ROOT/tests/thirdparty/bench.py" --profile "$LUA" \
    "$ROOT/target/diag/release/lua" --pipeline > "profile-$i.csv" || exit 1
done
python3 -B "$ROOT/tests/thirdparty/short_keys.py" profile-{1..12}.csv
```
