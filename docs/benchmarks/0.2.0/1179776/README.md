# CPU 热点与实施计划 / CPU sampling plan

Linux x86-64, Rust 1.100.1, stock Lua 5.5.1. Baseline full CLI from 5a1aec8,
unchanged in ordinary execution through 1179776. Hardware counters were
unavailable (EPERM). SIGPROF sampled the interrupted instruction pointer
using a process CPU clock. Samples are approximate, include startup and
may skid. They cannot measure IPC, cache misses or per-opcode cycle counts.

1. VM and table access first. In field_calls the ordinary Rust prefix and
   dispatch account for about 48% and 44% of 818 samples. Two four-byte
   buckets near 0x5b764 and 0x5b9fc account for 167 samples. Assembly loads
   a constant's payload and tag, then copies overlapping words at offsets
   9 and 12 through stack temporaries. C splits work between luaV_execute
   and luaH_getshortstr. Test field-wise reconstruction in table_key only.
   Preserve bounds checks, type tags, GC barriers, stack delta and ABI.
   Check disassembly, aliasing, hooks, yielded writes and missing keys.
2. JSON next. Ordinary json.lua spends roughly 73% of samples in dispatch
   and the two prefixes. Compare all four pipelines before extending the
   change to other constant operands. Inlining obscures individual lookups.
3. GC. Incremental GC samples include 51% dispatch and 23% outside the
   executable. Separate allocation, live marking and sweep before changing
   any collector policy. External samples cannot be attributed to malloc.
4. Coroutines. Empty and mixed transfers need separate measurements.
   Prefix, unroll and repeat_host sampled at 34%, 12% and 10%. Check
   callback dispatch and result transfer independently before optimizing.

Acceptance requires equal outputs, repeatable field improvements, no
confirmed main regression, diagnostics and official tests. Track the 1.10
C threshold separately from the version comparison. Recheck PGO separately.

## 定位与验证 / Attribution

在 field_calls 的普通构建中，818 次采样有 748 次处于快速执行或普通分派函数内。二者包含内联表操作，不能据此推算纯指令分派开销。官方 Lua 的 397 次样本中，约 62% 位于 luaV_execute，29% 位于 luaH_getshortstr。两端函数边界不同。

The timer requested a sample every 397 microseconds of process CPU time.
Linux delivered fewer signals. The four-byte PC bins were mapped to ELF
text symbols with nm after removing the PIE load address. Outside includes
external libraries and unmatched addresses. Compare shares within one run,
never sample totals across processes. c, rs and pgo are stock, baseline
full and baseline full PGO. new is the ordinary candidate. Each runtime
case repeated tests/runtime_matrix.lua 45 times per process. Each JSON
case used 2,200 pipeline work calls with checksum 24,459,600.

TValue has an eight-byte union and a one-byte tag on this ABI. In the
baseline prefix, the sequence at 0x5b748 loads bytes 12–15 and 9–12,
spills two overlapping words to the stack, then reloads both before use.
The hot samples include the consumer of these loads. This is consistent
with avoidable data movement. No hardware stall counter was available.
Reconstructing TValue from its two fields leaves layout and GC semantics
unchanged. Counting a mov from offset 12 followed within four instructions
by a mov from offset 9 with the same addressing expression gives a useful
build-specific check, not a portable compiler guarantee.

A separate nine-run check of tests/gc_cost.lua (median ms for construction,
live full collection, dead full collection) gave C 10.026/1.943/2.027,
ordinary Rust 11.970/1.844/1.771 and PGO 10.913/1.776/1.689. Collection
was stopped during construction. This small graph does not reproduce
incremental pacing. Measure allocation and step frequency before tuning sweep.

## 验收方法 / Validation

Each CSV other than functions.csv contains 12 paired rounds. Use the
median of per-round ratios. Timers exclude sampling. In the main and
pipeline files before means ordinary v0.1.1. In fields, repeat, isolated
and direct files it means the pre-change binary in the same build mode.
Release fields used seed 771, repeat 772, PGO fields 773. The isolated
runs used seeds 774 and 775 without concurrent compilation. A separate
soak continued throughout. Main runs used seed 604. Both PGO builds use
full with JSON training and default weights. One PGO direct comparison
ran out of temporary space during ABI testing and was discarded in full.

From this directory, run the following for each mode. The strict check
fails if any median exceeds 1.10 times C. The version check fails when
at least 10 of 12 paired ratios exceed 1.05 times v0.1.1.

```bash
for m in release pgo; do
  python3 -B ../../../../tools/perf_gate.py "$m-main.csv" "$m-pipeline.csv"
  python3 -B ../../../../tools/perf_gate.py --require-c-target "$m-main.csv" "$m-pipeline.csv"
done
```

## 实施结果 / Results at 2b993f9

只修改 table_key 对常量键的读取。两种普通前缀函数中的重叠加载模式各从 2 处降至 0 处，普通分派从 4 处降至 1 处。PGO 对应数量从 4、4、5 降至 1、1、1。此处计数是静态汇编特征，不能当作执行指令数。

| Workload | Release / prior | PGO / prior PGO | Release / C | PGO / C |
|---|---:|---:|---:|---:|
| field_read | 1.001 | 0.927 | 1.649 | 1.412 |
| field_write | 1.031 | 0.906 | 2.026 | 1.749 |
| field_inline | 0.955 | 0.758 | 1.798 | 1.458 |
| field_calls | 0.910 | 0.816 | 1.856 | 1.789 |
| mixed_alloc | 0.960 | 0.947 | 1.444 | 1.563 |
| gc_inc | 1.012 | 0.947 | 1.298 | 1.132 |
| coroutine | 1.087 | 1.047 | 1.301 | 1.080 |

Isolated runs above. Earlier field_calls ratios were 0.898 and 0.911
for ordinary builds and 0.851 for PGO. Ordinary JSON did not show a
consistent gain. PGO direct ratios for json.lua and lunajson were 0.950
and 0.939. No evidence of a general speedup across all workloads.

普通构建协程复测相对上一构建慢 5.1%、3.7%、5.5%（种子 776–778）。每组均有 6/12 轮慢于 1.05 倍。该差距需优先定位，不能因版本检查通过而忽略。下一步对比恢复过程、重复宿主调用和前缀分派的采样分布，先排除代码布局和编译差异，再考虑改变实现。

Both builds passed the 12-case v0.1.1 regression gate. Six ordinary
and eight PGO cases met the C threshold in the main matrix. Incremental
GC varied between 1.063 and 1.132 times C under PGO. All four JSON
pipelines still missed the strict target in that matrix.

Rust-only, C-only and full Cargo tests passed (123, 47 and 121).
Stock and probe builds passed all.lua with T. Linux strict ABI checks,
C11 and C++17 smoke links passed. Both full builds passed the targeted
Lua, interrupt and third-party checks. Windows and a full soak for this
revision remain outstanding. These results do not qualify a release.
