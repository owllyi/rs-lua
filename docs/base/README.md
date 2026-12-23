# C Lua 5.5.1 Base implementation record

This branch starts at 9460818. It is a development branch until the recovery rehearsal and acceptance checks in [the plan](plan.md) have passed. Use the ordinary full build without PGO for measurements.

## Reference measurements

Run `python3 tools/base_ir.py /path/to/official/luac /path/to/official/lua target/release/lua` with Callgrind 3.24.0. A local wrapper may supply the Valgrind runtime. Both hosts consume the same bytecode. Only these two historical attribution workloads stop GC. The two batch records in initial-ir.txt use the archived C and h192 binaries, with exact hashes. h192 is the historical 8817d76 build. These measurements do not describe the new interpreter.

## Removal and verification ledger

|Area|Reference or reason|Required change|State|
|---|---|---|---|
|Register certificate|lopcodes.h operands, lvm.c CALL|Remove private certificate at both loaders and VM skip|Removed. Loader and bytecode tests passed|
|Complete dispatch|lvm.c vmfetch and luaV_execute|One production interpreter. No prefix or leaf executor|Single executor. [85 source mappings](opcodes.md) checked, [C22 targeted coverage](cleanup.md) complete|
|Integer-only Proto executor|Public tracing compatibility|Audit public entry and use of stand-alone mode|Removed, see C7|
|Frames and value stack|ldo.c, lstate.h|Match ordinary and tail preparation, varargs, return, hook and error ordering|Controls pass. C11–C22 targeted review complete|
|Thread reentry|GC and API lifetimes|Retain safety properties of ea3823c without bringing back the previous VM|Ported. Safety review remains|
|Other historical shortcuts|Tables, strings, allocator, GC, standard libraries and host calls|Audit by source and feature, record disposition for each|[C22 ledger](cleanup.md)|
|Build and interface|C ABI, Rust API, binary exchange|Review release flags and specializations. Test all modes|C22 local modes passed. D platform acceptance remains|

## Behavior controls before changing execution

Run `make check-base-frames LUA_SRC=/path/to/lua-5.5.1/src` on Linux LP64 with the official static library and CLI. The host cases assert failure state and compare output. Lua cases assert events and values in each interpreter. The same Lua fixtures run through the Rust API in vm_frames.rs.

The independent design review cleared reference and fixture preparation only. At 9460818, the local full debug build matched eight of eleven C host transcripts. All eleven passed on C. Four of five Lua fixtures passed on the old interpreter, all five on C. These are deliberately failing controls before the rewrite.

|Control|Official or required behavior|Starting observation|
|---|---|---|
|tail_preflight|First failed reserve keeps definition 5 and line 7. Failure after entering the wide vararg callee keeps 180 nil arguments and the error|Definition 1, line -1 on first failure|
|debug_thread_retry|Retry the individual line table allocation, with eight sites per GC mode|Retry witness failed|
|thread_storage|216 byte C thread header, 240 with Rust continuation storage, 720 byte initial stack, 64 per frame|Full header 264, stack 720. Audit the additional state before claiming parity|
|vm_iteration|10 count events normally, 13 for three iterator suspensions|10 in both runs|

### C1 removal review

* Removed the CALL span certificate from both prototype loaders and the executor. CALL checks the active frame regardless of chunk origin. The bytecode tests include truncation, allocation failures and official exchange.
* Removed the Lua upvalue getter and setter recognizer in ltm and its plain-dispatch build switch. Both metamethods use luaT_callTM. The meta_access transcript matches the official interpreter.
* Removed all 47 forced inline annotations from src. Core-only, C, Rust and full feature checks pass. The release compiler remains free to inline.

### C2 frame preparation and entry

The VM now fetches the closure, limits and saved PC from the active frame at each entry. Normal Lua calls reserve the stack and CI before padding arguments. A host entry uses its existing continuation. Tail calls close captures before __call, check capacity against the hidden argument displacement and only then move slots. The actual function offset stays in ci.func. Negative reserve differences require no extra capacity. An invalid tail call cannot discard pending close variables or captures.

Nine host transcripts, including all four tail_preflight failures, match C in the full debug build. The four previously passing Lua controls still pass. This does not close the independent line-table, storage and iterator controls.

### C3 generic iteration

Follow lvm.c 1875–1905. TFORPREP consumes its paired TFORCALL, and a completed call consumes its paired TFORLOOP. The hook layer no longer guesses which fetches to ignore. A suspended iterator returns to the regular fetch path. Both counts (10 and 13) match C. All five Rust frame tests pass and the nine matching host transcripts remain unchanged.

### C4 callback and allocation safety

Ported the synchronous state reborrow and GC root changes from 213181f..ea3823c without importing the older interpreter. A null resume parent does not remove the callback's current borrow. Coroutine creation reloads its argument after a possible finalizer. Debug line construction keeps the original table and retries individual growth requests. Stack shrink preserves the highest open capture.

The full debug suite passed 117 tests plus the separate upstream bytecode exchange. Ten host transcripts matched, including both GC modes and all eight debug allocation sites per mode. The outstanding storage case measured 264 bytes for the full thread header and 88 per frame.

### C5 frame storage

CallInfo uses u32 offsets within the bounded Lua stack and bytecode, the prototype's byte-sized maxstacksize and the original OP_CALL C field. The host keeps its arbitrary API result count in Activation. The visible register limit follows the relocated base, independently of a hook grant and the number of suspended return values. No new raw pointers or unchecked indexing are required.

On Linux LP64 the full header returned from 264 to 240 bytes (216 for C plus 24 for Rust continuation state). Each FrameSlot went from 88 to 64 bytes. The unchanged storage test checked both one and two suspended frames and resumed them. All eleven host transcripts matched C, the 117 default full tests passed, and the explicit upstream exchange passed.

Release checkpoint ac70534 passed check-base-frames and 26 reviewed upstream scripts in tools/official.py. This is a partial suite. Ordinary full Callgrind measured 443.001 and 443.023 Ir/layer, versus 183.004 and 182.999 in the archived C interpreter. See [the raw counts](ac70534-ir.txt). This checkpoint still includes historical library shortcuts and incomplete dispatch work. Do not treat it as a frozen Base or assign the increase to one change.

### C6 standard library and host call paths

Removed the full-only function address table and direct builtin invocation. Coroutine yield now takes the registered callback path in each mode. String repetition uses the upstream n−1 copies plus a final string. Pattern matching tries every required position. Literal find still uses the upstream literal search. UTF-8 length uses the decoder for both whole and partial strings.

The Rust API, C API and full test runs passed 119, 47 and 117 tests respectively. Explicit upstream bytecode exchange passed on full. The full release passed the eleven host comparisons, five frame scripts and the same 26 reviewed scripts. The other two modes still require separate release checks.

### C7 single executor

Removed the separate integer interpreter, register array and Decoded representation. The legacy Dispatch selectors remain source-compatible aliases. All modes materialize a private closure and enter the real VM. Tracing uses normal count-hook suspension. Observers run after resume returns so they can panic or start nested traces without crossing the C guard. A non-integer constant still requires an executed LOADK to trigger the legacy error. The compiler-only configuration now includes the internal interpreter while host libraries remain feature-gated.

The test counts are 40 core, 122 Rust, 50 C and 120 full, plus one explicit upstream exchange each for Rust and full. The eight bytecode fixtures passed the upstream trace and round-trip comparisons. Added loop, nested trace, unwind and error cases. Two archived pre-removal traces matched byte for byte.

### C7 release profile

The full release of 388ad3c passed check-base-frames and all 26 reviewed upstream scripts. See [raw measurements](388ad3c-ir.txt). For GNU objdump on Linux x86-64 add `--breakdown` to the reference command. Add `--lackey /path/to/valgrind` to check the four recurring dispatch paths independently. The latter requires the same 24-iteration depth8 fixture and an exact address match. Pass the actual PIE load bias if different. The script fails on unexpected paths.

|Instructions charged through the next dispatch|C|192|388ad3c|Excess over C|
|---|---:|---:|---:|---:|
|CALL|97|185|200|103|
|RETURN1|43|121|125|82|
|GETUPVAL|22|60|60|38|
|MOVE|21|54|55|34|
|Recurring total|183|420|440|257|

Each row includes its share of fetch, frame transitions and the next indirect jump. The plan's historical table separated those costs. Do not add either shared cost again here. Lackey traced the instruction streams and Callgrind confirmed the full multiset of recurring PCs in both batches. The small residual from startup and run-to-run variation stays in the unrounded totals.

The CALL and RETURN1 spans together account for 185 of 257 additional instructions. Even perfect parity of those two spans alone would leave 255. Most of the gap is inside the interpreter symbol, which includes inlined code. The independent precall helper costs 60 versus 55 in C. The class counts show 93 extra moves or address calculations, 53 extra compares, 44 extra conditional jumps, 38 extra stack operations, 3 extra transfers and 26 other instructions. These are disjoint descriptive classes using the priority in base_ir.py. They cannot identify safety overhead or elapsed time on their own.

### C8 upvalue storage and relocation

The broader P0 host set detected 88 live bytes for a closure capturing one local (expected 80). The 192 representation carried both a physical slot pointer and an owner plus a stack offset. Restored the separate stack descriptor approach of 88e782a, retaining the current frame protocol. A live open cell holds its weak owner and absolute index. Only the sibling descriptor is read to resolve a slot. The VM commits a replacement descriptor after successful allocation and initialization. A failed resize leaves it untouched. Closing switches the payload to a value and keeps the write barriers. This differs from C's long-lived slot pointer to keep accesses to a suspended owner disjoint from the state borrow.

The unmodified closure_storage assertions passed from 0 through 180 captures, including closed-cell sharing. All eleven prior full debug host transcripts still match. The new release comparison target includes closure_storage as its twelfth host.

The C API release of f458657 subsequently passed make check-p0, including 35 continuation chains, 52 compiler comparisons, 104 loader round trips, 52 cross-engine executions and ten million coroutine lifecycles. Memcheck returned zero errors for six C hosts (closure_storage, upvalue_relocation, ancestor_access, debug_thread_retry, tail_preflight and thread_storage) and all five frame scripts. These results apply to this checkpoint only.

### C9 registry lookups, next and table marking

Removed the debug registry and per-thread hook slot hints, cached _LOADED registry slot, short-name conversion bypass and unused next hint path. Follow ldblib.c hookf, loadlib.c ll_require and ltable.c luaH_next. Kept Lua's array length hint, which is part of luaH_getn. Removed the private 32-tag batch traversal. Strong arrays and weak values now use the same scalar tag walk, preserving the Lua string exception.

The full release matched the 12 frame hosts, five frame scripts, search_edges and package_search. Eight independently compiled hosts matched C output (next, hook_lookup, package, gcweak, generational, gcopen, gcparams and gc_checkpoints).

The full release also passed the 26 reviewed upstream scripts. C API Release at 404708f passed check-p0 including ten million coroutine lifecycles and the eleven targeted Memcheck scenarios listed for C8. These are partial checks. Standalone all.lua, ABI and long runs are separate.

See the [checkpoint report in Chinese](progress-404708f.md) and raw [C8](f458657-ir.txt) and [C9](404708f-ir.txt) measurements. Rebuilding C8 in isolation reproduced all four C9 spans (203, 126, 79, 56). Of the 24 additional instructions since C7, 19 appeared in GETUPVAL by C8. The table changes had no observable effect on those four spans. Neither workload measures typical table operations.

### C10 comparison resume

Lua 5.5.1 lvm.c luaV_finishOp leaves a taken JMP at savedpc after a suspended comparison. Skipping directly to the destination lost one count event. The pre-fix full release failed vm_compare.lua on the first yielded EQ (3 events instead of 4). Both engines now pass all 32 combinations of EQ in both senses, LT, LE, LTI, LEI, GTI and GEI with two outcomes, suspended or uninterrupted. The full release also matched 12 C hosts, seven Lua controls and 26 reviewed scripts. The separate vm_return.lua compares transfer offsets and values before caller-side padding. Its pre-change control already matched the official interpreter.

### C11 return protocol

Lua 5.5.1 lvm.c 1769–1834 and ldo.c 607 separate variable closing, hook observation, result transfer and popping. Rust now does the same at the following points in 0957ed1. The state stores the original function offset separately from the virtual base. The host activation still owns its outermost transfer. This lets both interfaces unwind without making a C long jump across Rust frames.

|Entry|Published state and callback|Success and suspension|Controls|
|---|---|---|---|
|RETURN, execute.rs 683|Compute fixed/open result count. Save next PC. Only k saves nres, raises top if needed, then closes|Keep offsets through relocation. After a suspended close, luaV_resume line 63 restores top from nres and retries the same PC. Unlinked closers never repeat|vm_frame_lifetime, vm_return, y_unwind|
|RETURN0, RETURN1, lines 715, 742|Direct return if hooks disabled. Otherwise publish top and next PC for poscall|Nested frames return to base−1, truncate or pad, including MULTRET. A host exit reports the actual count to its activation|vm_return, hook_returns, hook_error|
|poscall, line 781|After close, the return hook sees actual results and the virtual frame. Reload state after callback|Use the original function slot for moving results, then pop and reset the caller line cursor. A failed hook exits before moving results|vm_return, y_hooks, hook_grants, hook_reserve|
|TAILCALL to C, line 649|Close open cells before resolving the target. A successful callback publishes its own result top|poscall uses that range without closing again. The continuation handles yields|tail_preflight, vm_iteration, coroutine.lua|

The VM checks for pending captures before a return without a close bit. A short return also checks that the original and virtual bases agree. Official luaK_finish only emits those forms for frames that do not require adjustment. Rust rejects an inconsistent chunk before reusing a frame. These guards still require independent safety review.

|Ordinary full build|First batch|Second batch|CALL|RETURN1|GETUPVAL|MOVE|
|---|---:|---:|---:|---:|---:|---:|
|[C9](404708f-ir.txt)|464.023|463.967|203|126|79|56|
|[Combined short returns](aca02dc-ir.txt)|471.990|472.021|203|134|79|56|
|[Separate C-style arms](0957ed1-ir.txt)|463.889|464.065|205|124|80|55|

The separate handlers recover eight instructions relative to the intermediate version. Compared with C9 the total is unchanged. Both C11 versions passed the full release frame matrix and 26 reviewed scripts, 122 full debug tests and the upstream bytecode exchange. The separated version also passed 124 Rust API tests plus its exchange and 50 C API tests.

C API Release at 0957ed1 passed check-p0, including 35 continuation chains, 864 retained thread cases, 52 compiler comparisons, 104 cross-loader round trips, 52 cross-engine executions and ten million coroutine lifecycles. All 13 Memcheck controls (the C8 set plus vm_return and vm_compare) reported zero errors. See [the checkpoint report](progress-0957ed1.md). Independent all.lua, ABI, Windows, soak, safety review and the complete timing matrix are still pending.

### C12 varargs, table.pack and diagnostic builds

Lua 5.5.1 ltm.c createvarargtab first roots an empty table, resizes it, sets n and fills the array in ascending order before the GC checkpoint and the copy into parameter position. ltablib.c tpack uses the API checkpoint first, moves the table before its arguments, consumes them in descending order and writes n last. c5f50e7 separates the two paths, removes init_varargs and cached_string and restores the distinct GETVARG and VARARG arms. The rooted resize in ltable.rs keeps the temporary hash private until success. Existing argument references, nil holes, modified n, hidden and named layouts, allocation retries, both GC modes and reuse after refusal are covered by vm_varargs.lua, pack_retry and vararg_retry.

Full Release passed the 13 host and eight Lua controls and 26 reviewed scripts. The extra diagnostic build found five stale accesses to compact frame fields. At 5fde627 cargo check --all-features passed, official-api-full matched 177683 driver events for api.lua and the checkmemory test exercised 2826 probes. Earlier builds did not pass this diagnostic configuration.

### C13 first frame and C14 host entry

The initial vararg_retry trace showed seven upstream allocations versus six in Rust. After excluding the first 64-byte CI the requests were identical (32-byte closure, two 48-byte tables, 24-byte hash, 31-byte array, 26-byte string). The first_frame fixture failed on 5fde627 because the first synchronous host call used base_ci. In b6ac9a3 the sentinel is invisible to debug access and every call gets its own frame. The two vararg traces now agree on seven allocation sites in both GC modes. Fifteen host controls, eight Lua controls, 123 full tests and 26 reviewed scripts passed.

A wide function reproduced a separate ordering error at b6ac9a3. The official first request extended the stack from 720 to 2560 bytes. Rust first requested the 64-byte frame. A single denial consequently produced LUA_ERRMEM on C but succeeded after emergency retry on Rust. As required by ldo.c luaD_reallocstack, stack relocation cannot invoke emergency GC. At fdbc68a the host and VM both enter via luaD_precall_lua. On reserve failure the callee is not visible, stack and CI failures remain distinct, and a second protected call succeeds. The host continuation retains its own result contract.

Full fdbc68a passed 123 tests plus official bytecode exchange, 16 release hosts, eight Lua controls and 26 reviewed scripts. C API Release passed check-p0 including ten million coroutine lifecycles. Ten C hosts and eight scripts reported zero Memcheck errors. [Ordinary full measurements](fdbc68a-ir.txt) were 468.031 and 467.920 Ir per layer against 182.966 and 182.952. The standalone Lua precall function dropped from 61 to 58, but the enclosing interpreter rose from 403 to 410. The combined difference since C11 is +4 Ir. Independent per-commit causality and timing are unmeasured.

### C15 constructors and list assignment

See [the implementation schedule and checkpoint report](stages.md) for the complete C1–C22 scope. NEWTABLE always consumes its paired EXTRAARG. SETLIST uses its own conditional extra word and the actual top for an open final batch. Both follow lvm.c 1413 and 1907. A rooted grow stages the hash before the array, even at unchanged hash capacity. The new list_retry case changed from six to seven allocation sites, matching C. Both collectors test refusal, emergency GC, retry and subsequent state reuse. The hook in vm_lists.lua replaced a fixed constructor with a smaller table. Unlike the official release, 35b0b28 rejected it. Commit 042d3b2 checks actual capacity for both forms and passes the fixture.

Full Release matched 17 C hosts, nine frame scripts and 26 reviewed upstream scripts. Eleven hosts and nine scripts passed targeted Memcheck. The api-probe build matched 177683 events and 2826 heap checks. Compare [the intermediate measurements](35b0b28-ir.txt) to [the corrected version](042d3b2-ir.txt). The four measured handlers do not include SETLIST. The observed shift from 472 to 455 reflects changes in compiled code outside the edited handler. No application speedup is inferred.

### C16 fetch and hook resumption

Compare lvm.c 1191–1238 and 1961, ldebug.c luaG_tracecall and luaG_traceexec, ldo.c luaD_hookcall and resume with execute.rs run and luaV_resume, lhooks.rs tracecall and trace and ldo.rs CallInfo. A fresh ordinary entry exposes the next PC during the call hook, then restores it. Vararg entry defers that event until after adjustment. Returning to a caller resumes at its saved offset. Fetch checks the immutable instruction before dispatching hooks, publishes the following offset for line/count tracing and reborrows the movable register storage afterwards. No register address survives dispatch. The CLI uses an atomic signal flag polled at fetch. A signal handler cannot borrow or mutate the VM. Rust uses logical frame offsets and the current mask in place of a cached pointer and relocation trap. The performance cost of that difference remains open.

The old one-shot skip on resume consumed the mark too early when the host changed the count period. Test hook_fetch.c at 6e53418 produced an extra callback on line 3 with period 3. Commit 8a09d00 stores a bit next to the tail flag in the interrupted frame. It consumes the bit after the count/line eligibility check, even when several instructions or another call intervenes. The coroutine marker separately distinguishes a pending fetch from a partially executed opcode. All 12 configurations matched, including stack growth, collection, hook replacement and nested calls. Test vm_fetch.lua checks call, tail, return and line events in source and stripped code. Both CLIs passed 16 interrupt cases each.

[The two ordinary full measurements](8a09d00-ir.txt) increased from 455 to 473 Ir per layer. The stack category increased from 51 to 67 with identical compare and conditional counts. These runs did not enable debug hooks. No attribution to callback cost or elapsed time follows.

### C17 register values and captures

This pass covers IDs 0–10, 79, 82 and 84 in [the source index](opcodes.md). The new workload covers legitimate compiler output. No workload-specific instruction sequences are recognized by the VM.

|Reference|Rust contract and evidence|
|---|---|
|lvm.c 1239–1292 MOVE, LOADI, LOADF, LOADK, LOADKX, LOADFALSE, LFALSESKIP, LOADTRUE, LOADNIL|Read before writing even when offsets alias. Use the signed Bx value, keep the integer or float tag and clear B+1 cells without changing close links. Skip one word only for the false skip form. Check the immutable vector and frame bounds before reading. vm_values.lua verifies values from both dump modes.|
|lvm.c 1256–1270 and 1970 EXTRAARG|Read the checked extra word as part of its parent. A standalone extra word is invalid. C15 covers paired NEWTABLE and SETLIST. vm_loadkx.lua forces constant indices 131072 and 131073. Both compilers emitted the corresponding LOADKX pairs. All four compiler/VM combinations loaded the stripped 131074-element chunk and verified every entry. Both stripped chunks had SHA-256 7e8bd44f2650130d88154f59ca048e4642dfcaccc45f64f18f8b96e362a53eb9.|
|lvm.c 1293–1305 GETUPVAL, SETUPVAL and lfunc.c 87, 197|Read or write an existing cell without publishing a synthetic full window. For open cells, lstate.rs capture_slot resolves the live owner's current storage for a single copy. Closed cells use their stored value and both collector barriers. The GC traces active open lists. See vm_open_upvalues.lua, upvalue_relocation.c, ancestor_access.c and the moving-stack unit test.|
|lvm.c 840 and 1935 CLOSURE|Publish the frame, allocate and zero the capture array, root the new object at A, then find each open cell or inherit the enclosing cell and apply the write barriers. Lower top to A+1 only on a due GC check. Keep the active root through all retry points. No pointer into the Lua stack survives allocation. Loader-only closed cells still use a temporary construction root.|
|lvm.c 1955 ERRNNIL and ldebug.c 817|Publish the error location only on a non-nil value. vm_values.lua verifies an initial declaration followed by a false-valued redefinition, including the exact source line and name.|

The baseline passed closure_retry.c before the change. It established the external contract, not the internal publication order. For each collector the host exercises all eight allocation positions with one or two denials, verifies collection before retry and reuses the state after failure. An additional Rust test denies the recursive upvalue cell twice. It forces full collection after the error, checks the unfinished object at the destination and verifies a successful recursive capture both before and after close. The loader and VM now have distinct initialization paths.

[Ordinary full measurements](359a9cb-ir.txt) gave 466 Ir per layer, down seven from C16 but up eleven from C15. The repeating path does not create closures. Do not interpret the difference as a closure speedup.

### C18 arithmetic, metamethods and concatenation

IDs 21–53 in [the source index](opcodes.md) follow Lua 5.5.1 lvm.c 1446–1640. The previous interpreter published PC and top, mapped forms back to a generic operator, then called luaO_rawarith for every binary or unary arithmetic operation. Commit eb20f0f keeps that generic interface for API calls and folding. The VM executes immediate, constant or register operations directly, using the same numeric helpers. Commit bd00d0f also selects each register bit operation at dispatch.

|C anchor|Execution and safety check|
|---|---|
|lvm.c 772–832, llimits.h luai_nummod and luai_numpow|Remove the private divisor-mask and floating significand paths. Handle zero and minus one explicitly, correct integer division and remainder towards floor, and apply the C sign test to the floating remainder. Retain the square case present upstream.|
|lvm.c 950–1050 and 1446–1561|Read the bounded operands before writing A. Integer operations wrap. POW and DIV use floating conversion. Bitwise operators require integral numbers without string coercion. Only MOD and IDIV publish the full frame ahead of a possible zero-divisor error. A successful primitive skips exactly one companion.|
|lvm.c 1562–1617, luaV_finishOp and ltm.c luaT_trybinTM|On a type miss, fetch MMBIN, MMBINI or MMBINK normally. Use the previous instruction's destination, signed immediate and flip flag where applicable. The frame and prototype root operands across the call. Reacquire the destination by offset on normal return or pop one result on resume. UNM and BNOT use two copies of the operand for a fallback.|
|lvm.c 1618–1640, 690–755, 888–896, lapi.c lua_concat|NOT never calls Lua. LEN publishes before a possible method call. CONCAT publishes the last input, reduces from the right and converts numeric operands only after checking the pair. Convert one operand at a time and bound total length by the Lua string limit. Check GC on normal opcode completion and positive-count API calls. Resume only finishes the reduction. No stack pointers or string views span an allocation.|

In concat_retry.c the old implementation released an external string during resume in both the final-pair and remaining-prefix cases. Lua held it until the following positive-count lua_concat. Commit 95fe74f matches this result and the original zero-count check. Both collectors also cover four allocation positions with one and two refusals. The injected debt tests use generational collection.

The 33 expressions in vm_arith.lua run with and without line data. Count hooks on the tested activation verify a single extra fetch for a paired fallback and none for direct unary or length calls. Each callback yields, resumes with two values and must deliver only the first. A separate case suspends the same CONCAT twice. The disassembly check counts the 33 opcode IDs in the test program and its loaded expressions. It is a static coverage check alongside the value and event assertions.

vm_arith_matrix.lua emits 12 operations on 29 × 29 operand pairs, including shifts across 64 bits, infinities, subnormals, signed zeros, overflow and zero divisors. The comparison includes diagnostics, integer tags and hexadecimal floating representations, with NaN payloads excluded. The C17 and intermediate C18 builds also passed this matrix.

Both [eb20f0f](eb20f0f-ir.txt) and [bd00d0f](bd00d0f-ir.txt) used about 468 Ir per ordinary call layer. The repeated path is MOVE, GETUPVAL, CALL and RETURN1. This does not time the removed arithmetic paths. The 10,092 output records matched the Lua 5.5.1 reference byte for byte. The common SHA-256 on Linux x86-64 was 8df5aa02d2e9e1ae372c0d92e79f6569e106f9cd74be6d9db8f3832fa1ad5170.

## C19 intermediate checkpoint 9a443a5

Table reads and writes use the initial probe and finish sequence in lvm.c 291–381, 1306–1445 and 1907–1934. The forwarded write probes the new target within the same loop iteration. A cold __newindex miss, a cached absence and insertion of a method are distinguishable at the 2,000th hop. Table cache flags share the existing epoch byte without sharing bits. In minor collections the short-string probe uses the same age decision as the remembered set. A failed probe carries no borrowed node across allocation or reentry. See tests/vm_tables.lua for callback suspension, receiver identity and the last-hop cases.

The [two batches](9a443a5-ir.txt) measure a steady-state layer containing CALL, RETURN1, GETUPVAL and MOVE. Their costs include the next dispatch. Of the 285 excess instructions per layer, 282 were in the interpreter symbol and three were in the separate Lua precall symbol. Inlining and register allocation affect this division. It measures neither stand-alone handler bodies nor the cost of Rust safety checks in isolation.

C19 remains open. In a separate test with a fresh 2,000-hop chain per trial, run a full incremental collection, stop automatic collection, force successive basic steps and assign a fresh short key to a table with spare hash capacity. The C build deferred the insertion on two intermediate steps. This build accepted it on every step. Review the black-table and white-key test in ltable.c 1106–1107 during marking and sweep. Step counts alone depend on GC scheduling and cannot be used as a portable oracle.

## C19 table access and sweep order · a386e42

The incremental case left open at 9a443a5 now agrees at all eight sample points. A reached object and a scanned strong table use separate bits in the existing epoch byte. The epoch alone governs reclamation. Initial key probing can defer a white key on a black table. A write that crosses the barrier clears the table's black bit. Heap::barrier continues to mark the child during marking. The Rust implementation does not reproduce the entire C grayagain algorithm.

The previous sweep prepended survivors and reversed their order every cycle. The revised sweep keeps the pending and live lists disjoint, appends each survivor and still prepends fresh allocations. One pointer per heap tracks the last survivor. Registering that survivor for finalization repairs the tail before ownership changes. A unit test exercises empty and non-empty survivor lists and repeated collections. The diagnostic build checks the cursor against the end of the live list. No extra per-object bytes or Lua-visible fields were added.

The regression in tests/vm_tables.lua requires observable deferral before the cycle finishes, a successful ordinary write, a second insertion on the touched table and a successful write after the cycle. The exact step numbers are observations from one Linux build. See the [instruction counts](a386e42-ir.txt) and [C-only controls](a386e42-c-controls.txt). The C19 review is limited to table access and its dependencies. Cross-module equivalence remains open.

[Read the C19 structural audit and control results (Chinese)](c19-review.md).

## C20 · Control flow, frame result counts and numeric loops

Production checkpoint c21534b0f6acbb704112aec97820990ae56c7d35, tree 0242f444727243e120b6ab07b18f5245ac79ea05. The subsequent test-only ec44b57 requires all 17 control opcodes in each trace. See the [protocol and comparison](control-protocol.md) and [raw Ir](c21534b-ir.txt).

Run `make check-base-control LUA_SRC=/path/to/lua-5.5.1/src` on the reference build in addition to check-base-frames. A count hook records the same official chunk in both hosts. The second pass also yields every seventh tick. The trace covers all 17 control opcodes, 380 fetches, 37 suspensions and two returns. Before 7e32104, 42 iterator fetches and 32 comparison metamethod fetches had the wrong requested result count. The host activation preserved correct final results. The fix installs the expected count on the Lua frame as well. Both the isolated fix and the completed rewrite match all 419 records byte for byte.

The new numeric matrix agrees with C on both C19 and C20 across 8,500 rows. Loop output is capped at four values and NaN payloads are ignored. The ordinary Release runs passed 26 C hosts, 15 Lua fixtures, 10,092 arithmetic rows and 26 selected upstream scripts. No interface, Rust API, C API and full passed 43, 135, 54 and 133 tests respectively. Rust API and full each passed one additional binary exchange. The 36 Release Memcheck cases and a separate trace build showed zero errors. The independent api.lua diagnostic matched stdout and 177,683 events, with 2,826 heap graph checks.

Two Ir batches measured 466.985 and 467.008 per layer against C at 183.024 and 183.024. The four repeating paths exclude numeric loop instructions. Two separate paired timing samples covered five workloads with GC enabled. None met 1.10. The full same-build acceptance, including Windows, is still open.

## C21 · Active frames and closing boundaries

Checkpoint 295e411198d1332de4a77c34d13b508bd48e0e20. See [control transfer evidence](activation-protocol.md), [intermediate counts](71936aa-ir.txt) and [final counts](295e411-ir.txt). The close protocol now distinguishes scope exit, result preservation and protected unwinding. The first fix removed 183 discrepancies in 1,440 records including 11 incorrect Lua depths. Suspending on every count event revealed 16 more placement differences in a separate control trace. The second fix uses the reserved frame top to protect objects, retaining the narrower prototype bounds for bytecode operands.

The two traces now match all 1,440 and 805 records. The final build passed 43 core, 136 Rust API, 54 C API and 134 full tests, with separate binary exchange in both Rust-enabled modes. The 29 C hosts, 16 Lua cases, 26 selected upstream scripts, 35 continuation chains and 864 retained thread cases passed. Memcheck covered 40 release and two diagnostic cases. Ordinary calls cost 488 Ir per layer against C at 183. The C22 cross-module review remains open.

## C22 · Cross-module review

The final code checkpoint is 8f01d43. The [ledger](cleanup.md) records the retired paths, remaining language boundaries and independent code review. This checkpoint passed targeted checks in all four feature configurations. The two release counts are 477.996 and 478.014 instructions per layer, compared with 182.981 and 183.001 for Lua 5.5.1. See [raw measurements](8f01d43-ir.txt) and the [path review](c22-review.md). Full D acceptance and the E restore rehearsal remain open.
