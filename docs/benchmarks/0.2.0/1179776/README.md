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
