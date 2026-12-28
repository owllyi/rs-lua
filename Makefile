CARGO ?= cargo
HOST_FLAGS = -std=c11 -Wall -Wextra -Werror -O2 -Isrc/c_api/include
LDLIBS = -Wl,--export-dynamic -ldl -lm -lpthread
RSLIB = target/release/librs_lua.a
HOSTS = shutdown_order vararg_retry pack_retry h01 integer_boundary value_boundary upvalue_bridge string_boundary e01 m01 m02 t01 m03 meta tm_index tm_ops tm_call y02 y03 errhandler mathlib utf8lib next threads loadfile tablelib baselib stringlib y01 y_unwind resume_oom host_loop io_pressure dump_reentry register y_methods warning check userdata constdiag package package_dl corolib oslib buffer allocswitch rundiag iolib stacklimit parsediag gcweak buffer_gc gcparams gc_checkpoints generational gcopen fixed stringstorage emergency emergency_load compiler_retry emergency_pending emergency_table emergency_key emergency_intern reader_retry fieldframes api_edges hook_lookup register_retry buffer_retry parserdepth aux_retry aux_format_retry hook_returns panic error_slots hook_error debug_options concat_buffer concat_retry debug_frames checkstack_api sourceid hook_many hook_reserve hook_grants
HOSTS += coroutine_boundary hook_fetch first_frame wide_frame list_retry tail_preflight upvalue_relocation ancestor_access debug_thread_retry
HOST_MODULES = target/host/callback.so target/host/pkgprobe.so target/host/pkgconsumer.so
.PHONY: build rust full test check reference
build:
	rustc --version | grep '^rustc 1\.100\.1 '
	$(CARGO) build --release --locked --no-default-features --features c-api

rust:
	$(CARGO) build --release --locked --no-default-features --features rust-api

full:
	$(CARGO) build --release --locked --no-default-features --features full

test: build $(HOST_MODULES)
	$(CARGO) test --locked --no-default-features --features c-api
	mkdir -p target/host
	set -e; for test in $(HOSTS); do \
	  $(CC) $(HOST_FLAGS) tests/c/$$test.c $(RSLIB) $(LDLIBS) -o target/host/$$test-rs; \
	  target/host/$$test-rs; done

reference: $(HOST_MODULES)
	test -f "$(LUA_SRC)/liblua.a"
	mkdir -p target/host
	set -e; for test in $(HOSTS); do \
	  $(CC) $(HOST_FLAGS) tests/c/$$test.c "$(LUA_SRC)/liblua.a" $(LDLIBS) -o target/host/$$test-c; \
	  target/host/$$test-c; done

check: reference test bytecode host-chunks numbers compiler frames vm hooks yielding-hooks warnings debuglib auxmeta check-accessors check-search check-runtime-edges check-dispatch-edges check-architecture check-stdlib-records
	target/host/debug_options-c >target/host/debug_options-c.txt
	target/host/debug_options-rs >target/host/debug_options-rs.txt
	cmp target/host/debug_options-c.txt target/host/debug_options-rs.txt
	target/host/hook_error-c >target/host/hook_error-c.txt
	target/host/hook_error-rs >target/host/hook_error-rs.txt
	cmp target/host/hook_error-c.txt target/host/hook_error-rs.txt
	target/host/error_slots-c >target/host/error_slots-c.txt
	target/host/error_slots-rs >target/host/error_slots-rs.txt
	cmp target/host/error_slots-c.txt target/host/error_slots-rs.txt
	target/host/hook_returns-c >target/host/hook_returns-c.txt
	target/host/hook_returns-rs >target/host/hook_returns-rs.txt
	cmp target/host/hook_returns-c.txt target/host/hook_returns-rs.txt
	target/host/hook_many-c >target/host/hook_many-c.txt
	target/host/hook_many-rs >target/host/hook_many-rs.txt
	cmp target/host/hook_many-c.txt target/host/hook_many-rs.txt
	target/host/hook_reserve-c >target/host/hook_reserve-c.txt
	target/host/hook_reserve-rs >target/host/hook_reserve-rs.txt
	cmp target/host/hook_reserve-c.txt target/host/hook_reserve-rs.txt
	target/host/hook_grants-c >target/host/hook_grants-c.txt
	target/host/hook_grants-rs >target/host/hook_grants-rs.txt
	cmp target/host/hook_grants-c.txt target/host/hook_grants-rs.txt
	target/host/emergency-c --dump >target/host/emergency-c.txt
	target/host/emergency-rs --dump >target/host/emergency-rs.txt
	cmp target/host/emergency-c.txt target/host/emergency-rs.txt
	target/host/emergency_intern-c --dump >target/host/intern-c.txt
	target/host/emergency_intern-rs --dump >target/host/intern-rs.txt
	grep -v "^threshold=" target/host/intern-c.txt >target/host/intern-c.trace
	grep -v "^threshold=" target/host/intern-rs.txt >target/host/intern-rs.trace
	cmp target/host/intern-c.trace target/host/intern-rs.trace
	target/host/fixed-c --dump >target/host/fixed-c.txt
	target/host/fixed-rs --dump >target/host/fixed-rs.txt
	cmp target/host/fixed-c.txt target/host/fixed-rs.txt
	target/host/package_dl-rs --deferred
	target/release/lua -E -e "package.path=''; package.cpath='./target/host/?.so'; local m,d=require('pkgprobe.sub'); assert(m[1]=='sub' and m[2]=='pkgprobe.sub' and m[3]==d)"
	target/host/mathlib-c --dump >target/host/math-c.txt
	target/host/mathlib-rs --dump >target/host/math-rs.txt
	cmp target/host/math-c.txt target/host/math-rs.txt
	target/host/hook_lookup-c >target/host/hook-lookup-c.txt
	target/host/hook_lookup-rs >target/host/hook-lookup-rs.txt
	cmp target/host/hook-lookup-c.txt target/host/hook-lookup-rs.txt
	target/host/baselib-c --dump >target/host/base-c.txt
	target/host/baselib-rs --dump >target/host/base-rs.txt
	cmp target/host/base-c.txt target/host/base-rs.txt
	target/host/oslib-c --dump >target/host/os-c.txt
	target/host/oslib-rs --dump >target/host/os-rs.txt
	cmp target/host/os-c.txt target/host/os-rs.txt
	target/host/iolib-c --dump >target/host/io-c.txt
	target/host/iolib-rs --dump >target/host/io-rs.txt
	cmp target/host/io-c.txt target/host/io-rs.txt
	$(CARGO) fmt --check
	$(CARGO) clippy --all-targets --all-features --locked -- -D warnings

target/host/callback.so: tests/c/callback.c src/c_api/include/lua.h
	mkdir -p target/host
	$(CC) $(HOST_FLAGS) -shared -fPIC $< -o $@

target/host/pkgprobe.so: tests/c/pkgprobe.c src/c_api/include/lua.h
	mkdir -p target/host
	$(CC) $(HOST_FLAGS) -shared -fPIC $< -o $@

target/host/pkgconsumer.so: tests/c/pkgprobe.c src/c_api/include/lua.h
	mkdir -p target/host
	$(CC) $(HOST_FLAGS) -shared -fPIC -DPKG_CONSUMER $< -o $@

.PHONY: bench-host
bench-host: build
	mkdir -p target/host
	$(CC) $(HOST_FLAGS) tests/c/bench.c "$(LUA_SRC)/liblua.a" $(LDLIBS) -o target/host/bench-c
	$(CC) $(HOST_FLAGS) tests/c/bench.c $(RSLIB) $(LDLIBS) -o target/host/bench-rs
	python3 tools/paired.py target/host/bench-c target/host/bench-rs target/host/timings.csv

.PHONY: bytecode
bytecode:
	mkdir -p target/bc
	$(CC) -O2 -Wall -Werror -I"$(LUA_SRC)" tests/c/trace.c "$(LUA_SRC)/liblua.a" $(LDLIBS) -o target/bc/trace
	$(CARGO) build --locked --example trace
	"$(LUA_SRC)/luac" -s -o target/bc/b01.luac tests/lua/b01.lua
	cmp target/bc/b01.luac tests/fixtures/b01.luac
	target/bc/trace target/bc/b01.luac >target/bc/c.txt
	target/debug/examples/trace target/bc/b01.luac >target/bc/rs.txt
	diff -u target/bc/c.txt target/bc/rs.txt
	set -e; for src in tests/lua/b02*.lua; do \
	  base="target/bc/$$(basename $$src .lua)"; \
	  "$(LUA_SRC)/luac" -s -o "$$base.c" "$$src"; \
	  target/bc/trace "$$base.c" > "$$base.ct"; \
	  target/debug/examples/trace "$$base.c" "$$base.rs" > "$$base.rt"; \
	  cmp "$$base.c" "$$base.rs"; diff -u "$$base.ct" "$$base.rt"; \
	  target/bc/trace "$$base.rs" | diff -u "$$base.ct" -; done

.PHONY: bench-vm
bench-vm:
	mkdir -p target/bc
	"$(LUA_SRC)/luac" -s -o target/bc/p01.luac tests/lua/p01.lua
	"$(LUA_SRC)/luac" -s -o target/bc/p02.luac tests/lua/p02.lua
	"$(LUA_SRC)/luac" -s -o target/bc/p03.luac tests/lua/p03.lua
	$(CC) $(HOST_FLAGS) tests/c/bench_vm.c "$(LUA_SRC)/liblua.a" $(LDLIBS) -o target/bc/bench-c
	$(CARGO) build --locked --release --example bench_vm
	python3 tools/measure_vm.py

.PHONY: bench-table-pool
bench-table-pool: full
	mkdir -p target/host
	$(CC) $(HOST_FLAGS) tests/c/bench_table_pool.c $(RSLIB) $(LDLIBS) -o target/host/table-pool
	@echo "mode shape cache | seconds retained_KiB | hits requests peak_cached_bytes"
	@set -e; for mode in incremental generational; do \
	  for shape in empty array record; do \
	    for cache in 0 1; do \
	      echo "$$mode $$shape $$cache"; \
	      target/host/table-pool "$$cache" "$$mode" "$$shape"; \
	    done; \
	  done; \
	done

.PHONY: bench-heap
bench-heap: build
	mkdir -p target/host
	$(CC) $(HOST_FLAGS) tests/c/bench_heap.c "$(LUA_SRC)/liblua.a" $(LDLIBS) -o target/host/heap-c
	$(CC) $(HOST_FLAGS) tests/c/bench_heap.c $(RSLIB) $(LDLIBS) -o target/host/heap-rs
	python3 tools/measure_heap.py

.PHONY: chunks
chunks:
	test -f "$(LUA_TESTS)/all.lua"
	$(CARGO) build --locked --example roundtrip
	python3 tools/chunks.py "$(LUA_SRC)/luac" "$(LUA_TESTS)"

.PHONY: host-chunks
host-chunks: build
	mkdir -p target/bc
	"$(LUA_SRC)/luac" -o target/bc/b03.luac tests/lua/b03.lua
	"$(LUA_SRC)/luac" -s -o target/bc/b03.strip tests/lua/b03.lua
	$(CC) $(HOST_FLAGS) tests/c/b03.c "$(LUA_SRC)/liblua.a" $(LDLIBS) -o target/bc/b03-c
	$(CC) $(HOST_FLAGS) tests/c/b03.c $(RSLIB) $(LDLIBS) -o target/bc/b03-rs
	target/bc/b03-c target/bc/b03.luac target/bc/b03.strip
	target/bc/b03-rs target/bc/b03.luac target/bc/b03.strip
	"$(LUA_SRC)/luac" -o target/bc/m02.luac tests/lua/m02.lua
	$(CC) $(HOST_FLAGS) tests/c/lua_call.c "$(LUA_SRC)/liblua.a" $(LDLIBS) -o target/bc/m02-c
	$(CC) $(HOST_FLAGS) tests/c/lua_call.c $(RSLIB) $(LDLIBS) -o target/bc/m02-rs
	target/bc/m02-c target/bc/m02.luac target/bc/b03.luac
	target/bc/m02-rs target/bc/m02.luac target/bc/b03.luac

.PHONY: bench-runtime
bench-runtime: build
	mkdir -p target/bc
	set -e; for name in p01 p02 p03; do \
	  "$(LUA_SRC)/luac" -s -o target/bc/$$name.luac tests/lua/$$name.lua; done
	$(CC) $(HOST_FLAGS) tests/c/bench_vm.c "$(LUA_SRC)/liblua.a" $(LDLIBS) -o target/bc/runtime-c
	$(CC) $(HOST_FLAGS) tests/c/bench_vm.c $(RSLIB) $(LDLIBS) -o target/bc/runtime-rs
	python3 tools/measure_runtime.py

.PHONY: check-accessors
check-accessors: build
	mkdir -p target/host
	"$(LUA_SRC)/lua" -E tests/lua/meta_access.lua >target/host/access-c.txt
	target/release/lua -E tests/lua/meta_access.lua >target/host/access-rs.txt
	cmp target/host/access-c.txt target/host/access-rs.txt

.PHONY: check-loops
check-loops: build
	"$(LUA_SRC)/lua" -E tests/accumulate.lua >target/accumulate.c.txt
	target/release/lua -E tests/accumulate.lua >target/accumulate.rs.txt
	cmp target/accumulate.c.txt target/accumulate.rs.txt
	"$(LUA_SRC)/lua" -E tests/leaf.lua
	target/release/lua -E tests/leaf.lua
	"$(LUA_SRC)/lua" -E tests/index_read.lua
	target/release/lua -E tests/index_read.lua
	"$(LUA_SRC)/lua" -E tests/while_dispatch.lua
	target/release/lua -E tests/while_dispatch.lua
	"$(LUA_SRC)/lua" -E tests/method_lookup.lua
	target/release/lua -E tests/method_lookup.lua
	mkdir -p target/bc
	$(CC) $(HOST_FLAGS) tests/c/bench_vm.c "$(LUA_SRC)/liblua.a" $(LDLIBS) -o target/bc/runtime-c
	$(CC) $(HOST_FLAGS) tests/c/bench_vm.c $(RSLIB) $(LDLIBS) -o target/bc/runtime-rs
	python3 tools/loops.py "$(LUA_SRC)/luac"

.PHONY: numbers
numbers: build
	mkdir -p target/host
	$(CC) $(HOST_FLAGS) tests/c/numbers.c "$(LUA_SRC)/liblua.a" $(LDLIBS) -o target/host/number-c
	$(CC) $(HOST_FLAGS) tests/c/numbers.c $(RSLIB) $(LDLIBS) -o target/host/number-rs
	target/host/number-c >target/host/number-c.txt
	target/host/number-rs >target/host/number-rs.txt
	diff -u target/host/number-c.txt target/host/number-rs.txt

.PHONY: compiler
compiler: build
	python3 tests/mixed_chunks.py "$(LUA_SRC)/lua" target/release/lua
	$(CARGO) build --locked --example compile
	mkdir -p target/text
	$(CC) $(HOST_FLAGS) tests/c/execute.c "$(LUA_SRC)/liblua.a" $(LDLIBS) -o target/text/execute-c
	$(CC) $(HOST_FLAGS) tests/c/execute.c $(RSLIB) $(LDLIBS) -o target/text/execute-rs
	python3 tools/compiler.py "$(LUA_SRC)/luac" host

.PHONY: bench-pipeline
bench-pipeline: build
	mkdir -p target/bc
	"$(LUA_SRC)/luac" -s -o target/bc/f01-perf.luac tests/lua/f01-perf.lua
	$(CC) $(HOST_FLAGS) tests/c/bench_pipeline.c "$(LUA_SRC)/liblua.a" $(LDLIBS) -o target/bc/pipeline-c
	$(CC) $(HOST_FLAGS) tests/c/bench_pipeline.c $(RSLIB) $(LDLIBS) -o target/bc/pipeline-rs
	python3 tools/measure_pipeline.py

.PHONY: bench-mixed
bench-mixed: build
	mkdir -p target/bc
	set -e; for name in p04 p05 p06 p07;do \
	  "$(LUA_SRC)/luac" -s -o target/bc/$$name.luac tests/lua/$$name.lua; done
	$(CC) $(HOST_FLAGS) tests/c/bench_vm.c "$(LUA_SRC)/liblua.a" $(LDLIBS) -o target/bc/runtime-c
	$(CC) $(HOST_FLAGS) tests/c/bench_vm.c $(RSLIB) $(LDLIBS) -o target/bc/runtime-rs
	python3 tools/mixed.py

.PHONY: frames
frames: build
	mkdir -p target/bc
	"$(LUA_SRC)/luac" -s -o target/bc/chain.luac tests/lua/f02-chain.lua
	"$(LUA_SRC)/luac" -s -o target/bc/results.luac tests/lua/f02-results.lua
	"$(LUA_SRC)/luac" -s -o target/bc/tail.luac tests/lua/f02-tail.lua
	$(CC) $(HOST_FLAGS) tests/c/frames.c "$(LUA_SRC)/liblua.a" $(LDLIBS) -o target/bc/frames-c
	$(CC) $(HOST_FLAGS) tests/c/frames.c $(RSLIB) $(LDLIBS) -o target/bc/frames-rs
	target/bc/frames-c target/bc/chain.luac target/bc/results.luac target/bc/tail.luac
	target/bc/frames-rs target/bc/chain.luac target/bc/results.luac target/bc/tail.luac

.PHONY: vm
vm: build
	mkdir -p target/vm
	$(CC) $(HOST_FLAGS) tests/c/execute.c "$(LUA_SRC)/liblua.a" $(LDLIBS) -o target/vm/execute-c
	$(CC) $(HOST_FLAGS) tests/c/execute.c $(RSLIB) $(LDLIBS) -o target/vm/execute-rs
	python3 tools/vm.py "$(LUA_SRC)/luac"

.PHONY: bench-varargs
bench-varargs: build
	mkdir -p target/bc
	set -e; for name in p08 p09; do \
	  "$(LUA_SRC)/luac" -s -o target/bc/$$name.luac tests/lua/$$name.lua; done
	$(CC) $(HOST_FLAGS) tests/c/bench_vm.c "$(LUA_SRC)/liblua.a" $(LDLIBS) -o target/bc/runtime-c
	$(CC) $(HOST_FLAGS) tests/c/bench_vm.c $(RSLIB) $(LDLIBS) -o target/bc/runtime-rs
	python3 tools/varargs.py

EXTRA ?= p10
.PHONY: bench-extra
bench-extra: build
	mkdir -p target/bc
	set -e; for name in $(EXTRA); do \
	  "$(LUA_SRC)/luac" -s -o target/bc/$$name.luac tests/lua/$$name.lua; done
	$(CC) $(HOST_FLAGS) tests/c/bench_vm.c "$(LUA_SRC)/liblua.a" $(LDLIBS) -o target/bc/runtime-c
	$(CC) $(HOST_FLAGS) tests/c/bench_vm.c $(RSLIB) $(LDLIBS) -o target/bc/runtime-rs
	python3 tools/extra.py $(EXTRA)

.PHONY: syntax-corpus
syntax-corpus:
	$(CARGO) build --locked --example compile --example compare
	python3 tools/corpus.py "$(LUA_SRC)/luac" "$(LUA_TESTS)"

.PHONY: bench-corpus
bench-corpus: build syntax-corpus
	$(CC) $(HOST_FLAGS) tests/c/bench_corpus.c "$(LUA_SRC)/liblua.a" $(LDLIBS) -o target/corpus/compile-c
	$(CC) $(HOST_FLAGS) tests/c/bench_corpus.c $(RSLIB) $(LDLIBS) -o target/corpus/compile-rs
	python3 tools/measure_corpus.py

.PHONY: host-corpus
host-corpus: host-chunks syntax-corpus
	set -e; set --; for f in target/corpus/*.ref; do "$(LUA_SRC)/luac" -o "$$f-expanded" "$$f-s"; set -- "$$@" "$$f" "$$f-s" "$$f-expanded"; done; \
	  target/bc/b03-c --corpus "$$@"; target/bc/b03-rs --corpus "$$@"

.PHONY: check-luac
check-luac:
	$(CARGO) build --locked --bin luac
	python3 tools/luac.py "$(LUA_SRC)/luac" "$(LUA_TESTS)"

.PHONY: check-utf8
check-utf8: build
	mkdir -p target/host
	$(CC) $(HOST_FLAGS) tests/c/utf8diff.c "$(LUA_SRC)/liblua.a" $(LDLIBS) -o target/host/utf8diff-c
	$(CC) $(HOST_FLAGS) tests/c/utf8diff.c $(RSLIB) $(LDLIBS) -o target/host/utf8diff-rs
	target/host/utf8diff-c >target/host/utf8diff-c.txt
	target/host/utf8diff-rs >target/host/utf8diff-rs.txt
	diff -u target/host/utf8diff-c.txt target/host/utf8diff-rs.txt

.PHONY: hooks
hooks: build
	mkdir -p target/host
	$(CC) $(HOST_FLAGS) tests/c/hooks.c "$(LUA_SRC)/liblua.a" $(LDLIBS) -o target/host/hooks-c
	$(CC) $(HOST_FLAGS) tests/c/hooks.c $(RSLIB) $(LDLIBS) -o target/host/hooks-rs
	target/host/hooks-c >target/host/hooks-c.txt
	target/host/hooks-rs >target/host/hooks-rs.txt
	diff -u target/host/hooks-c.txt target/host/hooks-rs.txt

.PHONY: abi
abi: build
	python3 tools/abi.py "$(LUA_SRC)"

.PHONY: bench-y
bench-y: build-y
	python3 tools/bench_y.py

.PHONY: build-y bench-transitions
bench-transitions: build-y
	python3 tools/bench_transitions.py

build-y: build
	mkdir -p target/host
	$(CC) $(HOST_FLAGS) tests/c/bench_y.c "$(LUA_SRC)/liblua.a" $(LDLIBS) -o target/host/ybench-c
	$(CC) $(HOST_FLAGS) tests/c/bench_y.c $(RSLIB) $(LDLIBS) -o target/host/ybench-rs

.PHONY: yielding-hooks
yielding-hooks: build
	mkdir -p target/host
	$(CC) $(HOST_FLAGS) tests/c/y_hooks.c "$(LUA_SRC)/liblua.a" $(LDLIBS) -o target/host/y-hooks-c
	$(CC) $(HOST_FLAGS) tests/c/y_hooks.c $(RSLIB) $(LDLIBS) -o target/host/y-hooks-rs
	target/host/y-hooks-c >target/host/y-hooks-c.txt
	target/host/y-hooks-rs >target/host/y-hooks-rs.txt
	diff -u target/host/y-hooks-c.txt target/host/y-hooks-rs.txt
	$(CC) $(HOST_FLAGS) tests/c/hook_inherit.c "$(LUA_SRC)/liblua.a" $(LDLIBS) -o target/host/inherit-c
	$(CC) $(HOST_FLAGS) tests/c/hook_inherit.c $(RSLIB) $(LDLIBS) -o target/host/inherit-rs
	target/host/inherit-c >target/host/inherit-c.txt
	target/host/inherit-rs >target/host/inherit-rs.txt
	cmp target/host/inherit-c.txt target/host/inherit-rs.txt

.PHONY: warnings
warnings: build
	mkdir -p target/host
	$(CC) $(HOST_FLAGS) tests/c/warning.c "$(LUA_SRC)/liblua.a" $(LDLIBS) -o target/host/warning-c
	$(CC) $(HOST_FLAGS) tests/c/warning.c $(RSLIB) $(LDLIBS) -o target/host/warning-rs
	target/host/warning-c --dump >target/host/warning-c.txt 2>&1
	target/host/warning-rs --dump >target/host/warning-rs.txt 2>&1
	diff -u target/host/warning-c.txt target/host/warning-rs.txt

.PHONY: official
official: build
	mkdir -p target/host
	$(CC) -std=c11 -Wall -Wextra -Werror -O2 -I"$(LUA_SRC)" tests/c/official.c "$(LUA_SRC)/liblua.a" $(LDLIBS) -o target/host/official-c
	$(CC) $(HOST_FLAGS) tests/c/official.c $(RSLIB) $(LDLIBS) -o target/host/official-rs
	python3 tools/official.py "$(LUA_TESTS)" target/host/official-c target/host/official-rs

.PHONY: check-lua
check-lua: build
	python3 tools/lua_cli.py "$(LUA_SRC)" target/release/lua
	python3 tools/cli_edges.py "$(LUA_SRC)" target/release/lua

.PHONY: debuglib
debuglib: build
	mkdir -p target/host
	$(CC) $(HOST_FLAGS) tests/c/debuglib.c "$(LUA_SRC)/liblua.a" $(LDLIBS) -o target/host/debuglib-c
	$(CC) $(HOST_FLAGS) tests/c/debuglib.c $(RSLIB) $(LDLIBS) -o target/host/debuglib-rs
	target/host/debuglib-c >target/host/debuglib-c.txt
	target/host/debuglib-rs >target/host/debuglib-rs.txt
	diff -u target/host/debuglib-c.txt target/host/debuglib-rs.txt
	"$(LUA_SRC)/lua" -E tests/lua/debug_options.lua >target/host/options-c.txt
	target/release/lua -E tests/lua/debug_options.lua >target/host/options-rs.txt
	cmp target/host/options-c.txt target/host/options-rs.txt

.PHONY: auxmeta
auxmeta: build
	mkdir -p target/host
	$(CC) $(HOST_FLAGS) tests/c/auxmeta.c "$(LUA_SRC)/liblua.a" $(LDLIBS) -o target/host/auxmeta-c
	$(CC) $(HOST_FLAGS) tests/c/auxmeta.c $(RSLIB) $(LDLIBS) -o target/host/auxmeta-rs
	target/host/auxmeta-c >target/host/auxmeta-c.txt 2>target/host/auxmeta-c.err
	target/host/auxmeta-rs >target/host/auxmeta-rs.txt 2>target/host/auxmeta-rs.err
	diff -u target/host/auxmeta-c.txt target/host/auxmeta-rs.txt
	diff -u target/host/auxmeta-c.err target/host/auxmeta-rs.err

.PHONY: check-main-subset
check-main-subset: build
	python3 tools/main_subset.py "$(LUA_SRC)" "$(LUA_TESTS)" target/release/lua

.PHONY: check-files-subset
check-files-subset: build
	python3 tools/files_subset.py "$(LUA_SRC)" "$(LUA_TESTS)" target/release/lua

.PHONY: official-api
official-api: build
	test -f "$(LUA_SRC)/liblua.a"
	test -f "$(LUA_TESTS)/api.lua"
	python3 tools/official_api.py "$(LUA_SRC)" "$(LUA_TESTS)"
	python3 tools/official_api.py "$(LUA_SRC)" "$(LUA_TESTS)" --supplement
	python3 tools/official_api.py "$(LUA_SRC)" "$(LUA_TESTS)" --states
	python3 tools/official_api.py "$(LUA_SRC)" "$(LUA_TESTS)" --panic
	python3 tools/official_api.py "$(LUA_SRC)" "$(LUA_TESTS)" --allocator
	python3 tools/official_api.py "$(LUA_SRC)" "$(LUA_TESTS)" --memerr

.PHONY: check-memerr
check-memerr: build
	python3 -B tools/memerr.py "$(LUA_SRC)" "$(LUA_TESTS)" --csv target/memerr.csv

.PHONY: check-memerr-dense
check-memerr-dense: build
	python3 -B tools/memerr.py "$(LUA_SRC)" "$(LUA_TESTS)" --dense-bytes --csv target/memerr-dense.csv

.PHONY: check-host-api
check-host-api:
	python3 -B tools/host_api.py docs/api-status.csv --csv target/host-imports.csv

.PHONY: check-parser-limits
check-parser-limits: build
	mkdir -p target/host
	$(CC) $(HOST_FLAGS) tests/c/parserlimits.c "$(LUA_SRC)/liblua.a" $(LDLIBS) -o target/host/parserlimits-c
	$(CC) $(HOST_FLAGS) tests/c/parserlimits.c $(RSLIB) $(LDLIBS) -o target/host/parserlimits-rs
	target/host/parserlimits-c >target/host/parserlimits-c.txt
	target/host/parserlimits-rs >target/host/parserlimits-rs.txt
	cmp target/host/parserlimits-c.txt target/host/parserlimits-rs.txt
	cat target/host/parserlimits-rs.txt

.PHONY: check-luac-bounds
check-luac-bounds: check-parser-limits
	python3 tools/luac_bounds.py "$(LUA_SRC)" target/release/luac

.PHONY: check-heavy
check-heavy: build
	mkdir -p target/host
	$(CC) $(HOST_FLAGS) tests/c/heavy.c "$(LUA_SRC)/liblua.a" $(LDLIBS) -o target/host/heavy-c
	$(CC) $(HOST_FLAGS) tests/c/heavy.c $(RSLIB) $(LDLIBS) -o target/host/heavy-rs
	python3 -B tools/heavy.py "$(LUA_TESTS)" target/host/heavy-c target/host/heavy-rs target/heavy.csv

.PHONY: official-cross
official-cross: build
	mkdir -p target/host
	$(CC) -std=c11 -Wall -Wextra -Werror -O2 -I"$(LUA_SRC)" tests/c/official.c "$(LUA_SRC)/liblua.a" $(LDLIBS) -o target/host/cross-text-c
	$(CC) -std=c11 -Wall -Wextra -Werror -O2 -DOFFICIAL_CROSS -I"$(LUA_SRC)" tests/c/official.c "$(LUA_SRC)/liblua.a" $(LDLIBS) -o target/host/cross-c
	$(CC) $(HOST_FLAGS) -DOFFICIAL_CROSS tests/c/official.c $(RSLIB) $(LDLIBS) -o target/host/cross-rs
	python3 -B tools/official_cross.py "$(LUA_TESTS)" "$(LUA_SRC)" target/release target/host target/official-cross.csv

.PHONY: check-luac-semantics
check-luac-semantics: build
	python3 -B tools/luac_semantics.py "$(LUA_SRC)" target/release/luac

.PHONY: check-programs check-portable
check-programs: build
	python3 -B tests/programs.py "$(LUA_SRC)/lua" target/release/lua

check-portable: build
	python3 -B tests/portable.py "$(LUA_TESTS)" "$(LUA_SRC)/lua" target/release/lua

.PHONY: check-interrupt check-stability check-standalone
check-interrupt: build
	python3 -B tests/interrupt.py "$(LUA_SRC)/lua" target/release/lua

check-stability: build
	"$(LUA_SRC)/lua" -E tests/finalizer_edges.lua
	target/release/lua -E tests/finalizer_edges.lua
	"$(LUA_SRC)/lua" -E tests/weak_generations.lua
	target/release/lua -E tests/weak_generations.lua
	"$(LUA_SRC)/lua" -E tests/resurrection.lua
	target/release/lua -E tests/resurrection.lua
	timeout 60 "$(LUA_SRC)/lua" -E tests/resume_stress.lua
	timeout 60 target/release/lua -E tests/resume_stress.lua
	timeout 100 "$(LUA_SRC)/lua" -E tests/stability.lua
	timeout 100 target/release/lua -E tests/stability.lua

check-standalone: build
	python3 -B tests/standalone.py "$(LUA_TESTS)" main.lua "$(LUA_SRC)/lua" target/release/lua

.PHONY: check-continuation-chain
check-continuation-chain: build
	LUA_SRC="$(LUA_SRC)" sh tests/continuation_chain.sh "$(RSLIB)"

.PHONY: check-cross-error
check-cross-error: build
	$(CC) $(HOST_FLAGS) tests/c/cross_thread_error.c "$(LUA_SRC)/liblua.a" $(LDLIBS) -o target/error-c
	$(CC) $(HOST_FLAGS) tests/c/cross_thread_error.c $(RSLIB) $(LDLIBS) -o target/error-rs
	@set -e; for run in target/error-c target/error-rs; do \
	  "$$run" 0 handler reader-local; \
	  "$$run" direct-load; \
	  for handler in plain handler; do \
	    for entry in callback reader writer; do "$$run" 0 "$$handler" "$$entry"; done; \
	    for depth in 1 2 4 16 64 128 160; do \
	      for entry in callback hook reader writer mixed; do \
	        "$$run" "$$depth" "$$handler" "$$entry"; \
	        "$$run" "$$depth" "$$handler" "$$entry" null; \
	      done; \
	    done; \
	  done; \
	done

.PHONY: check-library-calls
check-library-calls: build
	"$(LUA_SRC)/lua" -E tests/library_calls.lua >target/library-calls.c.txt
	target/release/lua -E tests/library_calls.lua >target/library-calls.rs.txt
	cmp target/library-calls.c.txt target/library-calls.rs.txt

.PHONY: check-recovery-memory
check-recovery-memory: build
	timeout 30 "$(LUA_SRC)/lua" -E tests/recovery_memory.lua
	timeout 30 target/release/lua -E tests/recovery_memory.lua check-retention

.PHONY: check-scan-compare
check-scan-compare: build
	"$(LUA_SRC)/lua" -E tests/scan_compare.lua >target/scan-compare.c.txt
	target/release/lua -E tests/scan_compare.lua >target/scan-compare.rs.txt
	cmp target/scan-compare.c.txt target/scan-compare.rs.txt

.PHONY: check-resume-arity
check-resume-arity: build
	"$(LUA_SRC)/lua" -E tests/resume_arity.lua >target/resume-arity.c.txt
	target/release/lua -E tests/resume_arity.lua >target/resume-arity.rs.txt
	cmp target/resume-arity.c.txt target/resume-arity.rs.txt
	"$(LUA_SRC)/lua" -E tests/call_switch.lua >target/call-switch.c.txt
	target/release/lua -E tests/call_switch.lua >target/call-switch.rs.txt
	cmp target/call-switch.c.txt target/call-switch.rs.txt

.PHONY: check-table-writes
check-table-writes: build
	"$(LUA_SRC)/lua" -E tests/table_writes.lua >target/table-writes.c.txt
	target/release/lua -E tests/table_writes.lua >target/table-writes.rs.txt
	cmp target/table-writes.c.txt target/table-writes.rs.txt
	"$(LUA_SRC)/lua" -E tests/table_reserve.lua >target/table-reserve.c.txt
	target/release/lua -E tests/table_reserve.lua >target/table-reserve.rs.txt
	cmp target/table-reserve.c.txt target/table-reserve.rs.txt
	"$(LUA_SRC)/lua" -E tests/field_copy.lua >target/field-copy.c.txt
	target/release/lua -E tests/field_copy.lua >target/field-copy.rs.txt
	cmp target/field-copy.c.txt target/field-copy.rs.txt

.PHONY: check-byte-ranges
check-byte-ranges: build
	"$(LUA_SRC)/lua" -E tests/byte_ranges.lua >target/byte-ranges.c.txt
	target/release/lua -E tests/byte_ranges.lua >target/byte-ranges.rs.txt
	cmp target/byte-ranges.c.txt target/byte-ranges.rs.txt
.PHONY: check-short-calls
check-short-calls: build
	"$(LUA_SRC)/lua" -E tests/short_calls.lua >target/short-calls.c.txt
	target/release/lua -E tests/short_calls.lua >target/short-calls.rs.txt
	cmp target/short-calls.c.txt target/short-calls.rs.txt
	"$(LUA_SRC)/lua" -E tests/pattern_sets.lua >target/pattern-sets.c.bin
	target/release/lua -E tests/pattern_sets.lua >target/pattern-sets.rs.bin
	cmp target/pattern-sets.c.bin target/pattern-sets.rs.bin

.PHONY: check-bit-calls
check-bit-calls: build
	"$(LUA_SRC)/lua" -E tests/bit_calls.lua >target/bit-calls.c.txt
	target/release/lua -E tests/bit_calls.lua >target/bit-calls.rs.txt
	cmp target/bit-calls.c.txt target/bit-calls.rs.txt

.PHONY: check-type-calls
check-type-calls: build
	"$(LUA_SRC)/lua" -E tests/type_calls.lua >target/type-calls.c.txt
	target/release/lua -E tests/type_calls.lua >target/type-calls.rs.txt
	cmp target/type-calls.c.txt target/type-calls.rs.txt

.PHONY: check-frame-prefix
check-frame-prefix: build
	"$(LUA_SRC)/lua" -E tests/frame_prefix.lua >target/frame-prefix.c.txt
	target/release/lua -E tests/frame_prefix.lua >target/frame-prefix.rs.txt
	"$(LUA_SRC)/lua" -E tests/frame_batches.lua
	target/release/lua -E tests/frame_batches.lua
	cmp target/frame-prefix.c.txt target/frame-prefix.rs.txt

.PHONY: check-profile
check-profile: build
	$(CARGO) build --locked --release --no-default-features --features vm-profile --bin lua --target-dir target/diag
	python3 -B tests/thirdparty/check_profile.py "$(LUA_SRC)/lua" target/release/lua target/diag/release/lua

.PHONY: check-numeric-calls
check-numeric-calls: build
	"$(LUA_SRC)/lua" -E tests/numeric_calls.lua >target/numeric-calls.c.txt
	target/release/lua -E tests/numeric_calls.lua >target/numeric-calls.rs.txt
	cmp target/numeric-calls.c.txt target/numeric-calls.rs.txt

.PHONY: check-resume-soak
check-resume-soak: build
	timeout 300 "$(LUA_SRC)/lua" -E tests/resume_stress.lua 100000
	timeout 300 target/release/lua -E tests/resume_stress.lua 100000

.PHONY: check-age-barrier
check-age-barrier: build
	"$(LUA_SRC)/lua" -E tests/weak_cycle.lua
	target/release/lua -E tests/weak_cycle.lua
	$(CC) -std=c11 -Wall -Wextra -Werror -O2 -I"$(LUA_SRC)" tests/c/gc_phase.c "$(LUA_SRC)/liblua.a" $(LDLIBS) -o target/gc-phase
	target/gc-phase
	"$(LUA_SRC)/lua" -E tests/list_gc.lua
	target/release/lua -E tests/list_gc.lua
	$(CC) -std=c11 -Wall -Wextra -Werror -O2 -DREFERENCE_AGES -I"$(LUA_SRC)" tests/c/age_barrier.c "$(LUA_SRC)/liblua.a" $(LDLIBS) -o target/age-c
	$(CC) $(HOST_FLAGS) tests/c/age_barrier.c $(RSLIB) $(LDLIBS) -o target/age-rs
	target/age-c
	target/age-rs
	$(CARGO) test --locked --no-default-features --features c-api --lib userdata_barrier_ages
	$(CARGO) test --locked --no-default-features --features c-api --lib p0_

.PHONY: check-dump-blocks
check-dump-blocks: build
	$(CC) $(HOST_FLAGS) tests/c/dump_blocks.c "$(LUA_SRC)/liblua.a" $(LDLIBS) -o target/blocks-c
	$(CC) $(HOST_FLAGS) tests/c/dump_blocks.c $(RSLIB) $(LDLIBS) -o target/blocks-rs
	target/blocks-c >target/blocks-c.txt
	target/blocks-rs >target/blocks-rs.txt
	cmp target/blocks-c.txt target/blocks-rs.txt

.PHONY: check-large-dump
check-large-dump: build
	$(CC) $(HOST_FLAGS) tests/c/dump_large.c "$(LUA_SRC)/liblua.a" $(LDLIBS) -o target/dump-large-c
	$(CC) $(HOST_FLAGS) tests/c/dump_large.c $(RSLIB) $(LDLIBS) -o target/dump-large-rs
	target/dump-large-c target/c.full target/c.strip
	target/dump-large-rs target/rs.full target/rs.strip
	cmp target/c.full target/rs.full
	cmp target/c.strip target/rs.strip

.PHONY: check-search
check-search: build
	mkdir -p target/host
	"$(LUA_SRC)/lua" -E tests/search_edges.lua >target/host/search-c.out
	target/release/lua -E tests/search_edges.lua >target/host/search-rs.out
	cmp target/host/search-c.out target/host/search-rs.out
	"$(LUA_SRC)/lua" -E tests/package_search.lua >target/host/package-search-c.out
	target/release/lua -E tests/package_search.lua >target/host/package-search-rs.out
	cmp target/host/package-search-c.out target/host/package-search-rs.out

.PHONY: check-runtime-edges
check-runtime-edges: build
	"$(LUA_SRC)/lua" -E tests/reader_handler.lua
	target/release/lua -E tests/reader_handler.lua
	"$(LUA_SRC)/lua" -E tests/binary_reader.lua
	target/release/lua -E tests/binary_reader.lua
	mkdir -p target/host
	"$(LUA_SRC)/lua" -E tests/runtime_edges.lua >target/host/runtime-edges-c.out
	target/release/lua -E tests/runtime_edges.lua >target/host/runtime-edges-rs.out
	cmp target/host/runtime-edges-c.out target/host/runtime-edges-rs.out
	"$(LUA_SRC)/lua" -E tests/sum_copies.lua >target/host/sum-copies-c.out
	target/release/lua -E tests/sum_copies.lua >target/host/sum-copies-rs.out
	cmp target/host/sum-copies-c.out target/host/sum-copies-rs.out
	"$(LUA_SRC)/lua" -E tests/numeric_paths.lua >target/host/numeric-paths-c.out
	target/release/lua -E tests/numeric_paths.lua >target/host/numeric-paths-rs.out
	cmp target/host/numeric-paths-c.out target/host/numeric-paths-rs.out
	LC_ALL=C "$(LUA_SRC)/lua" -E tests/string_buffers.lua >target/host/string-buffers-c.out
	LC_ALL=C target/release/lua -E tests/string_buffers.lua >target/host/string-buffers-rs.out
	cmp target/host/string-buffers-c.out target/host/string-buffers-rs.out
	"$(LUA_SRC)/lua" -E tests/register_edges.lua >target/host/register-edges-c.out
	target/release/lua -E tests/register_edges.lua >target/host/register-edges-rs.out
	cmp target/host/register-edges-c.out target/host/register-edges-rs.out
	$(CC) $(HOST_FLAGS) tests/c/table_storage.c "$(LUA_SRC)/liblua.a" $(LDLIBS) -o target/host/table-storage-c
	$(CC) $(HOST_FLAGS) tests/c/table_storage.c $(RSLIB) $(LDLIBS) -o target/host/table-storage-rs
	target/host/table-storage-c >target/host/table-storage-c.out
	target/host/table-storage-rs >target/host/table-storage-rs.out
	cmp target/host/table-storage-c.out target/host/table-storage-rs.out
	$(CC) $(HOST_FLAGS) tests/c/table_borders.c "$(LUA_SRC)/liblua.a" $(LDLIBS) -o target/host/table-borders-c
	$(CC) $(HOST_FLAGS) tests/c/table_borders.c $(RSLIB) $(LDLIBS) -o target/host/table-borders-rs
	target/host/table-borders-c >target/host/table-borders-c.out
	target/host/table-borders-rs >target/host/table-borders-rs.out
	cmp target/host/table-borders-c.out target/host/table-borders-rs.out
	"$(LUA_SRC)/lua" -E tests/table_borders.lua >target/host/table-borders-lua-c.out
	target/release/lua -E tests/table_borders.lua >target/host/table-borders-lua-rs.out
	cmp target/host/table-borders-lua-c.out target/host/table-borders-lua-rs.out
	$(CC) $(HOST_FLAGS) tests/c/table_order.c "$(LUA_SRC)/liblua.a" $(LDLIBS) -o target/host/table-order-c
	$(CC) $(HOST_FLAGS) tests/c/table_order.c $(RSLIB) $(LDLIBS) -o target/host/table-order-rs
	target/host/table-order-c >target/host/table-order-c.out
	target/host/table-order-rs >target/host/table-order-rs.out
	cmp target/host/table-order-c.out target/host/table-order-rs.out
	TZ=UTC LC_ALL=C "$(LUA_SRC)/lua" -E tests/os_diagnostics.lua >target/host/os-diag-c.out
	TZ=UTC LC_ALL=C target/release/lua -E tests/os_diagnostics.lua >target/host/os-diag-rs.out
	cmp target/host/os-diag-c.out target/host/os-diag-rs.out
	TZ=UTC LC_ALL=C "$(LUA_SRC)/lua" -E tests/os_format.lua >target/host/os-format-c.out
	TZ=UTC LC_ALL=C target/release/lua -E tests/os_format.lua >target/host/os-format-rs.out
	cmp target/host/os-format-c.out target/host/os-format-rs.out

.PHONY: check-dispatch-edges
check-dispatch-edges: build
	mkdir -p target/host
	"$(LUA_SRC)/lua" -E tests/dispatch_edges.lua >target/host/dispatch-c.out
	target/release/lua -E tests/dispatch_edges.lua >target/host/dispatch-rs.out
	cmp target/host/dispatch-c.out target/host/dispatch-rs.out

.PHONY: check-stdlib-records
check-stdlib-records: build
	mkdir -p target/host
	set -e; export TZ=UTC0 LC_ALL=C; \
	for t in stdlib_records stdlib_formats stdlib_ranges stdlib_numeric stdlib_strings; do \
	  for mode in incremental generational; do \
	    out=target/host/$$t-$$mode; \
	    "$(LUA_SRC)/lua" -E -e "collectgarbage('$$mode')" "tests/$$t.lua" >"$$out-c.out"; \
	    target/release/lua -E -e "collectgarbage('$$mode')" "tests/$$t.lua" >"$$out-rs.out"; \
	    cmp "$$out-c.out" "$$out-rs.out"; \
	  done; \
	done

.PHONY: check-architecture
check-architecture: build
	mkdir -p target/host
	"$(LUA_SRC)/lua" -E tests/architecture_edges.lua >target/host/architecture-c.out
	target/release/lua -E tests/architecture_edges.lua >target/host/architecture-rs.out
	cmp target/host/architecture-c.out target/host/architecture-rs.out

.PHONY: check-churn check-soak-day
check-churn: build
	"$(LUA_SRC)/lua" -E tests/coroutine_churn.lua >target/churn-c.log
	target/release/lua -E tests/coroutine_churn.lua >target/churn-rs.log
	cmp target/churn-c.log target/churn-rs.log
	tail -1 target/churn-rs.log

# Pin the executable for the full run and reserve a distinct log per run.
check-soak-day: build
	@set -e; dir=$$(mktemp -d target/soak.XXXXXXXX); \
	cp target/release/lua "$$dir/lua"; \
	sha256sum "$$dir/lua" | tee "$$dir/sha256"; \
	echo "Progress in $$dir/day.log"; \
	"$$dir/lua" -E tests/soak.lua 86400 >"$$dir/day.log" 2>&1; \
	python3 -B tools/verify_soak.py "$$dir" target/release/lua

.PHONY: check-stacklevel
check-stacklevel:
	mkdir -p target/stack-probe
	printf '%s  %s\n' e0331ba5557c09ba844c11a54810ca7cc01998638316d5192e252a2ab0a2d407 "$(LUA_TESTS)/calls.lua" | sha256sum -c -
	sed -n '375,398p' "$(LUA_TESTS)/calls.lua" >target/stack-probe/reader.lua
	$(CARGO) build --locked --lib --no-default-features --features stack-probe --target-dir target/stack-probe
	$(CC) -std=c11 -Wall -Wextra -Werror -O2 -DREFERENCE_STACK -I"$(LUA_SRC)" tests/c/stacklevel.c "$(LUA_SRC)/liblua.a" $(LDLIBS) -o target/stack-probe/ref
	$(CC) $(HOST_FLAGS) tests/c/stacklevel.c target/stack-probe/debug/librs_lua.a $(LDLIBS) -o target/stack-probe/rs
	target/stack-probe/ref target/stack-probe/reader.lua >target/stack-probe/ref.log
	target/stack-probe/rs target/stack-probe/reader.lua >target/stack-probe/rs.log
	cmp target/stack-probe/ref.log target/stack-probe/rs.log
	cat target/stack-probe/rs.log
	target/stack-probe/ref tests/stacklevel.lua >target/stack-probe/deep-c.log
	target/stack-probe/rs tests/stacklevel.lua >target/stack-probe/deep-rs.log
	cmp target/stack-probe/deep-c.log target/stack-probe/deep-rs.log

.PHONY: check-gc-param
check-gc-param:
	mkdir -p target/param-probe
	printf '%s  %s\n' 5a7a6e525752c97221fbabc4ea4374692e59b3167f6f836d10ceffef16574e03 "$(LUA_TESTS)/gengc.lua" | sha256sum -c -
	sed -n '4,12p;162,195p' "$(LUA_TESTS)/gengc.lua" >target/param-probe/params.lua
	$(CARGO) build --locked --lib --no-default-features --features gc-param-probe --target-dir target/param-probe
	$(CC) -std=c11 -Wall -Wextra -Werror -O2 -DREFERENCE_PARAMS -I"$(LUA_SRC)" tests/c/param_probe.c "$(LUA_SRC)/liblua.a" $(LDLIBS) -o target/param-probe/ref
	$(CC) $(HOST_FLAGS) tests/c/param_probe.c target/param-probe/debug/librs_lua.a $(LDLIBS) -o target/param-probe/rs
	target/param-probe/ref target/param-probe/params.lua >target/param-probe/ref.out
	target/param-probe/rs target/param-probe/params.lua >target/param-probe/rs.out
	cmp target/param-probe/ref.out target/param-probe/rs.out

.PHONY: check-ordered-interrupts
check-ordered-interrupts: build
	python3 -B tests/standalone.py "$(LUA_TESTS)" main.lua "$(LUA_SRC)/lua" target/release/lua --ordered-interrupts

.PHONY: check-proto-probe
check-proto-probe:
	mkdir -p target/proto-probe
	printf '%s  %s\n' b63335ff980dd318f1cc4aa81bbd54952afc7ac3688c7d9042ea4c45e9993663 "$(LUA_TESTS)/code.lua" e0331ba5557c09ba844c11a54810ca7cc01998638316d5192e252a2ab0a2d407 "$(LUA_TESTS)/calls.lua" | sha256sum -c -
	sed -n '1,85p' "$(LUA_TESTS)/code.lua" >target/proto-probe/code.lua
	sed -n '567,589p' "$(LUA_TESTS)/calls.lua" >target/proto-probe/calls.lua
	$(CARGO) build --locked --lib --no-default-features --features proto-probe --target-dir target/proto-probe
	$(CC) -std=c11 -Wall -Wextra -Werror -O2 -DREFERENCE_PROTO -I"$(LUA_SRC)" tests/c/proto_probe.c "$(LUA_SRC)/liblua.a" $(LDLIBS) -o target/proto-probe/ref
	$(CC) $(HOST_FLAGS) tests/c/proto_probe.c target/proto-probe/debug/librs_lua.a $(LDLIBS) -o target/proto-probe/rs
	cd target/proto-probe && ./ref code.lua calls.lua ../../tests/absline.lua >ref.log && ./rs code.lua calls.lua ../../tests/absline.lua >rs.log && cmp ref.log rs.log && cat rs.log

.PHONY: check-t-userdata
check-t-userdata: build
	@mkdir -p target/testud
	@grep -E '  (events|gc|coroutine)\.lua$$' tests/lua551.sha256 >target/testud/sums
	@(cd "$(LUA_TESTS)" && sha256sum -c -) <target/testud/sums
	$(CC) -std=c11 -Wall -Wextra -Werror -shared -fPIC -I"$(LUA_SRC)" tests/c/t_userdata.c -o target/testud/testud.so
	sed -n '332,353p' "$(LUA_TESTS)/events.lua" >target/testud/events.lua
	sed -n '714,723p' "$(LUA_TESTS)/coroutine.lua" >target/testud/coroutine.lua
	sed -n '404,436p' "$(LUA_TESTS)/gc.lua" >target/testud/gc.lua
	@set -e; for lua in "$(LUA_SRC)/lua" target/release/lua; do \
	  "$$lua" -E -e 'T=assert(package.loadlib("./target/testud/testud.so","luaopen_testud"))()' target/testud/events.lua; \
	  "$$lua" -E -e 'T=assert(package.loadlib("./target/testud/testud.so","luaopen_testud"))()' target/testud/coroutine.lua; \
	  "$$lua" -E -e 'T=assert(package.loadlib("./target/testud/testud.so","luaopen_testud"))()' tests/c_yield_close.lua; \
	  for mode in incremental generational; do \
	    "$$lua" -E -e "collectgarbage('$$mode')" -e 'T=assert(package.loadlib("./target/testud/testud.so","luaopen_testud"))()' target/testud/gc.lua; \
	    "$$lua" -E -e 'T=assert(package.loadlib("./target/testud/testud.so","luaopen_testud"))()' tests/ud_resurrection.lua "$$mode"; \
	  done; \
	done

.PHONY: check-staged-host
check-staged-host: build
	LUA_SRC="$(LUA_SRC)" sh tests/staged.sh
	@set -e; for lib in "$(LUA_SRC)/liblua.a" "$(RSLIB)"; do \
	  $(CC) -std=c11 -Wall -Wextra -Werror -Isrc/c_api/include tests/c/no_growth.c "$$lib" $(LDLIBS) -o target/no-growth; \
	  target/no-growth; echo "$$lib no-growth GC passed"; \
	done

.PHONY: check-process-status
check-process-status: build
	python3 -B tools/process_status.py "$(LUA_SRC)" "$(LUA_TESTS)"

.PHONY: check-t-stress
check-t-stress: build
	python3 -B tools/t_stress.py "$(LUA_SRC)" "$(LUA_TESTS)"

.PHONY: check-full-thread-storage
check-full-thread-storage: full
	mkdir -p target/host
	$(CC) $(HOST_FLAGS) -DRS_LUA_FULL tests/c/thread_storage.c $(RSLIB) $(LDLIBS) -o target/host/full-thread-storage
	target/host/full-thread-storage

# Compile one host at a time to keep the extra disk footprint bounded.
.PHONY: check-p0-hosts
check-p0-hosts: build $(HOST_MODULES)
	@set -eu; dir=$$(mktemp -d target/p0-hosts.XXXXXXXX); \
	trap 'rm -f "$$dir/host"; rmdir "$$dir"' EXIT; \
	for engine in c rs; do \
	  if test "$$engine" = c; then lib="$(LUA_SRC)/liblua.a"; else lib="$(RSLIB)"; fi; \
	  for test in shutdown_order finalizer_ownership closure_storage thread_storage stacklimit buffer_retry gc_credit library_steps y01 y_unwind resume_oom warning emergency_pending emergency_load compiler_retry emergency_table emergency_key emergency_intern intern_resize package_dl; do \
	    echo "$$engine $$test"; \
	    $(CC) $(HOST_FLAGS) tests/c/$$test.c "$$lib" $(LDLIBS) -o "$$dir/host"; \
	    timeout 90 "$$dir/host"; \
	    if test "$$engine:$$test" = rs:package_dl; then timeout 90 "$$dir/host" --deferred; fi; \
	  done; \
	done

# Local Linux P0 regression. Keep shared test outputs and pressure tests serial.
.PHONY: check-p0
.NOTPARALLEL: check-p0
check-p0: check-p0-hosts check-stability check-age-barrier check-t-stress \
          check-t-userdata check-cross-error check-continuation-chain check-memerr check-runtime-edges \
          check-staged-host official-api official-cross check-churn
	@echo "P0 regression passed. Standalone all.lua, ABI and 24 CPU-hour soak are separate checks."

.PHONY: official-private
official-private: check-stacklevel
	sh tests/stack_recovery.sh target/stack-probe/debug/librs_lua.a
	python3 -B tools/official_api.py "$(LUA_SRC)" "$(LUA_TESTS)" --private target/stack-probe/debug/librs_lua.a --counts
	python3 -B tools/official_api.py "$(LUA_SRC)" "$(LUA_TESTS)" --stored-warnings
	python3 -B tools/official_api.py "$(LUA_SRC)" "$(LUA_TESTS)" --whole-memerr target/stack-probe/debug/librs_lua.a

.PHONY: official-layout
official-layout: check-stacklevel
	python3 -B tools/official_api.py "$(LUA_SRC)" "$(LUA_TESTS)" --table-layout target/stack-probe/debug/librs_lua.a

.PHONY: official-api-full
official-api-full:
	RS_LUA_LTESTS_STACK=1 $(CARGO) build --locked --lib --no-default-features --features api-probe --target-dir target/api-probe
	python3 -B tools/official_api.py "$(LUA_SRC)" "$(LUA_TESTS)" --whole-api target/api-probe/debug/librs_lua.a --counts
	$(CC) $(HOST_FLAGS) tests/c/checkmemory.c target/api-probe/debug/librs_lua.a $(LDLIBS) -o target/api-probe/checkmemory
	target/api-probe/checkmemory

.PHONY: official-code
official-code: check-proto-probe
	sh tests/code_probe.sh target/proto-probe/debug/librs_lua.a

.PHONY: official-scripts official-main official-goto official-gc
official-scripts:
	$(CARGO) build --locked --lib --release --no-default-features --features stack-probe,proto-probe --target-dir target/calls-probe
	python3 -B tools/official_scripts.py "$(LUA_SRC)" "$(LUA_TESTS)" target/calls-probe/release/librs_lua.a

official-main: build
	python3 -B tools/official_main.py "$(LUA_SRC)" "$(LUA_TESTS)" target/release/librs_lua.rlib

official-goto: build
	$(CARGO) build --locked --lib --no-default-features --features c-api,reserved-global --target-dir target/reserved-probe
	python3 -B tools/official_goto.py "$(LUA_SRC)" "$(LUA_TESTS)" target/release/librs_lua.a target/reserved-probe/debug/librs_lua.a

official-gc:
	$(CARGO) build --locked --lib --no-default-features --features api-probe,gc-param-probe --target-dir target/api-probe
	python3 -B tools/official_gc.py "$(LUA_SRC)" "$(LUA_TESTS)" target/api-probe/debug/librs_lua.a
	python3 -B tools/official_gc.py "$(LUA_SRC)" "$(LUA_TESTS)" target/api-probe/debug/librs_lua.a --generational
	$(CC) -std=c11 -Wall -Wextra -Werror -O2 -DREFERENCE_AGES -I"$(LUA_SRC)" tests/c/userdata_ages.c "$(LUA_SRC)/liblua.a" $(LDLIBS) -o target/api-probe/ages-c
	$(CC) $(HOST_FLAGS) tests/c/userdata_ages.c target/api-probe/debug/librs_lua.a $(LDLIBS) -o target/api-probe/ages-rs
	target/api-probe/ages-c >target/api-probe/ages-c.out
	target/api-probe/ages-rs >target/api-probe/ages-rs.out
	cmp target/api-probe/ages-c.out target/api-probe/ages-rs.out
	$(CC) $(HOST_FLAGS) -DCHECK_HEAP tests/c/finalizer_ownership.c target/api-probe/debug/librs_lua.a $(LDLIBS) -o target/api-probe/finalizers-rs
	target/api-probe/finalizers-rs

.PHONY: official-all-private
official-all-private:
	$(CARGO) build --locked --lib --release --no-default-features --features api-probe,gc-param-probe,reserved-global,proto-probe --target-dir target/calls-probe
	python3 -B tools/official_all.py "$(LUA_SRC)" "$(LUA_TESTS)" target/calls-probe/release/librs_lua.rlib

# The external reference exchange is opt-in. This target
# must not report success without comparing an actual upstream interpreter.
.PHONY: check-native
check-native: build
	test -x "$(LUA_SRC)/lua"
	$(CARGO) run --quiet --locked --features rust-api --example native_stream
	LUA_SRC="$(LUA_SRC)" RS_LUA_FFI_REFERENCE="$(LUA_SRC)/lua" RS_LUA_FFI_CANDIDATE=target/release/lua \
	  $(CARGO) test --locked --features full --test 'native*' -- --include-ignored
	$(CARGO) test --locked --features rust-api --doc
	$(CARGO) test --locked --features rust-macros --test native_macros --test native_lifetime
	$(CARGO) test --locked --features rust-macros --doc

# Linux only. Compare one Rust cdylib and one C module across three hosts.
.PHONY: check-native-cdylib
check-native-cdylib: build
	test -x "$(LUA_SRC)/lua"
	$(CARGO) build --locked --profile native-release --features full --lib
	python3 -B tests/native_cdylib/run.py "$(LUA_SRC)/lua" target/release/lua \
	  target/native-release/librs_lua.rlib --pairs 2 --calls 5000

# Linux / GNU ld. Probe actual routes, including a positive control.
.PHONY: check-native-route
check-native-route:
	$(CARGO) build --locked --profile native-release --no-default-features --features full --lib
	mkdir -p target/native-route
	$(CC) $(HOST_FLAGS) -c tests/native_route/guard.c -o target/native-route/guard.o
	rustc --edition=2024 tests/native_route/probe.rs --extern rs_lua=target/native-release/librs_lua.rlib \
	  -C link-arg=target/native-route/guard.o -C link-arg=-Wl,--wrap=rs_invoke_c -o target/native-route/probe
	target/native-route/probe
	$(CC) $(HOST_FLAGS) tests/native_route/identity.c target/native-release/librs_lua.a $(LDLIBS) -o target/native-route/identity
	target/native-route/identity

# Catch core dependencies on items gated behind either public API.
.PHONY: check-core-only
check-core-only:
	CC=false AR=false $(CARGO) check --locked --no-default-features --lib

# Independent of 'build' and the C reference. Keep the artifact under test
# separate so a simultaneous dual build cannot replace the rlib.
.PHONY: check-native-only
check-native-only: check-core-only
	CC=false AR=false $(CARGO) build --locked --profile native-release --target-dir target/native-only --no-default-features --features rust-api --lib --example native_stream
	target/native-only/native-release/examples/native_stream
	ar t target/native-only/native-release/librs_lua.rlib >target/native-only/members.txt
	! grep -E '(^|/)protect\.o$$' target/native-only/members.txt
	nm -g --defined-only target/native-only/native-release/librs_lua.rlib >target/native-only/symbols.txt
	! grep -E ' [[:alpha:]] (lua_|luaL_|luaopen_|rs_)' target/native-only/symbols.txt
	CC=false AR=false $(CARGO) test --locked --no-default-features --features rust-api --lib --test 'native*'
	CC=false AR=false $(CARGO) test --locked --no-default-features --features rust-macros --test native_macros --test native_lifetime

.PHONY: check-native-official
check-native-official: check-native-only
	CC=false AR=false LUA_SRC="$(LUA_SRC)" $(CARGO) test --locked --no-default-features --features rust-api --test native_bytecode official_binary_exchange -- --ignored
	$(CC) -std=c11 -Wall -Wextra -Werror -O2 -I"$(LUA_SRC)" tests/c/official.c "$(LUA_SRC)/liblua.a" $(LDLIBS) -o target/native-only/reference
	rustc --edition=2024 tests/native_route/official.rs --extern rs_lua=target/native-only/native-release/librs_lua.rlib -o target/native-only/host
	python3 -B tools/official.py "$(LUA_TESTS)" target/native-only/reference target/native-only/host \
	  tpack.lua pm.lua vararg.lua utf8.lua bitwise.lua math.lua strings.lua sort.lua constructs.lua goto.lua closure.lua \
	  calls.lua gengc.lua gc.lua literals.lua events.lua nextvar.lua db.lua errors.lua locals.lua coroutine.lua cstack.lua

# Run sequentially because C-only and full builds share release output paths.
.PHONY: check-api-matrix
check-api-matrix:
	test -x "$(LUA_SRC)/lua"
	CC=false AR=false LUA_SRC="$(LUA_SRC)" $(CARGO) test --locked -- --include-ignored
	$(MAKE) test
	$(MAKE) full
	LUA_SRC="$(LUA_SRC)" RS_LUA_FFI_REFERENCE="$(LUA_SRC)/lua" RS_LUA_FFI_CANDIDATE=target/release/lua \
	  $(CARGO) test --locked --features full -- --include-ignored
	$(MAKE) check-native-route

.PHONY: check-base-frames
check-base-frames: full
	mkdir -p target/base
	set -eu; for test in hook_fetch first_frame wide_frame list_retry pack_retry vararg_retry closure_storage closure_retry concat_retry tm_index emergency_table table_order table_borders table_storage gcweak tail_preflight ancestor_access debug_thread_retry dump_anchor string_cache_live upvalue_relocation thread_storage resume_oom hook_grants hook_reserve hook_returns hook_error y_hooks; do \
	  $(CC) -std=c11 -Wall -Wextra -Werror -O2 -I"$(LUA_SRC)" tests/c/$$test.c "$(LUA_SRC)/liblua.a" $(LDLIBS) -o target/base/official; \
	  $(CC) $(HOST_FLAGS) -DRS_LUA_FULL tests/c/$$test.c $(RSLIB) $(LDLIBS) -o target/base/rust; \
	  target/base/official >target/base/$$test.c.out; \
	  target/base/rust >target/base/$$test.rs.out; \
	  cmp target/base/$$test.c.out target/base/$$test.rs.out; \
	done
	set -eu; for test in vm_frame_lifetime vm_open_upvalues vm_reentry vm_debug_reread vm_nested_debug vm_iteration vm_return vm_compare vm_varargs vm_lists vm_fetch vm_values vm_loadkx vm_arith vm_tables vm_control vm_close_boundary; do \
	  "$(LUA_SRC)/lua" -E tests/$$test.lua; \
	  target/release/lua -E tests/$$test.lua; \
	done
	"$(LUA_SRC)/lua" -E tests/vm_arith_matrix.lua >target/base/arith.c.out
	target/release/lua -E tests/vm_arith_matrix.lua >target/base/arith.rs.out
	cmp target/base/arith.c.out target/base/arith.rs.out
	"$(LUA_SRC)/lua" -E tests/vm_control_matrix.lua >target/base/control.c.out
	target/release/lua -E tests/vm_control_matrix.lua >target/base/control.rs.out
	cmp target/base/control.c.out target/base/control.rs.out

.PHONY: check-base-control
check-base-control:
	$(CARGO) build --locked --lib --no-default-features --features stack-probe --target-dir target/stack-probe
	$(CC) -std=c11 -Wall -Wextra -Werror -O2 -DREFERENCE_CONTROL -I"$(LUA_SRC)" tests/c/control_trace.c "$(LUA_SRC)/liblua.a" $(LDLIBS) -o target/stack-probe/control-c
	$(CC) $(HOST_FLAGS) tests/c/control_trace.c target/stack-probe/debug/librs_lua.a $(LDLIBS) -o target/stack-probe/control-rs
	"$(LUA_SRC)/luac" -o target/stack-probe/control.luac tests/vm_control_trace.lua
	target/stack-probe/control-c target/stack-probe/control.luac >target/stack-probe/control.c.out
	target/stack-probe/control-rs target/stack-probe/control.luac >target/stack-probe/control.rs.out
	cmp target/stack-probe/control.c.out target/stack-probe/control.rs.out
	"$(LUA_SRC)/luac" -o target/stack-probe/activation.luac tests/vm_activation_trace.lua
	target/stack-probe/control-c target/stack-probe/activation.luac activation >target/stack-probe/activation.c.out
	target/stack-probe/control-rs target/stack-probe/activation.luac activation >target/stack-probe/activation.rs.out
	cmp target/stack-probe/activation.c.out target/stack-probe/activation.rs.out

.PHONY: check-base-strings
check-base-strings: full
	mkdir -p target/base
	"$(LUA_SRC)/lua" -E tests/vm_string_boundaries.lua >target/base/strings.c.out
	target/release/lua -E tests/vm_string_boundaries.lua >target/base/strings.rs.out
	cmp target/base/strings.c.out target/base/strings.rs.out

.PHONY: check-base-coverage
check-base-coverage: check-base-control
	python3 -B tools/base_coverage.py "$(LUA_SRC)" >target/stack-probe/opcodes.csv
