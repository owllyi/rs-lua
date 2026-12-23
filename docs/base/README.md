# C Lua 5.5.1 Base implementation record

This branch starts at 9460818. It is a development branch until the recovery rehearsal and acceptance checks in [the plan](plan.md) have passed. Use the ordinary full build without PGO for measurements.

## Reference measurements

Run `python3 tools/base_ir.py /path/to/official/luac /path/to/official/lua target/release/lua` with Callgrind 3.24.0. A local wrapper may supply the Valgrind runtime. Both hosts consume the same bytecode. Only these two historical attribution workloads stop GC. The two batch records in initial-ir.txt use the archived C and h192 binaries, with exact hashes. h192 is the historical 8817d76 build. These measurements do not describe the new interpreter.

## Removal and verification ledger

|Area|Reference or reason|Required change|State|
|---|---|---|---|
|Register certificate|lopcodes.h operands, lvm.c CALL|Remove private certificate at both loaders and VM skip|Pending|
|Complete dispatch|lvm.c vmfetch and luaV_execute|One production interpreter. No prefix or leaf executor|Pending|
|Integer-only Proto executor|Public tracing compatibility|Audit public entry and use of stand-alone mode|Pending|
|Frames and value stack|ldo.c, lstate.h|Match ordinary and tail preparation, varargs, return, hook and error ordering|Pending|
|Thread reentry|GC and API lifetimes|Retain safety properties of ea3823c without bringing back the previous VM|Pending|
|Other historical shortcuts|Tables, strings, allocator, GC, standard libraries and host calls|Audit by source and feature, record disposition for each|Pending|
|Build and interface|C ABI, Rust API, binary exchange|Review release flags and specializations. Test all modes|Pending|
