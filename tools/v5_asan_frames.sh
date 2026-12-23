#!/usr/bin/env bash
# Linux x86-64. Use one Rust ASan runtime for the host and instrumented C API.
# Run from the project root with a prebuilt ASan CLI and matching static library.
set -euo pipefail
ref=${1:?Lua 5.5.1 source directory with lua and liblua.a}
exe=${2:?instrumented c-api lua}
lib=${3:?matching instrumented static library}
rt="$(rustc --print target-libdir)/librustc-stable_rt.asan.a"
work=$(mktemp -d)
trap 'rm -f "$work"/{ref,host,host.o,ref.out,rs.out}; rmdir "$work"' EXIT
export ASAN_OPTIONS=halt_on_error=1:detect_leaks=1
nm "$exe" | grep ' T __asan_init$' >/dev/null
nm "$lib" 2>/dev/null | grep ' U __asan_init$' >/dev/null
compare() {
    cmp "$work/ref.out" "$work/rs.out"
    printf 'PASS %s\n' "$1"
}
for test in vm_activation vm_frame_lifetime vm_open_upvalues vm_reentry vm_debug_reread vm_nested_debug \
    vm_iteration vm_return vm_compare vm_varargs vm_lists vm_fetch vm_values vm_loadkx \
    vm_arith vm_tables vm_control vm_close_boundary vm_tail_results vm_arith_matrix vm_control_matrix
do
    "$ref/lua" -E "tests/$test.lua" >"$work/ref.out"
    "$exe" -E "tests/$test.lua" >"$work/rs.out"
    compare "$test"
done
libs=(-Wl,--export-dynamic -ldl -lm -lpthread)
for test in hook_fetch first_frame wide_frame list_retry pack_retry vararg_retry closure_storage \
    closure_retry concat_retry tm_index emergency_table table_order table_borders table_storage \
    gcweak tail_preflight ancestor_access debug_thread_retry dump_anchor string_cache_live \
    upvalue_relocation thread_storage resume_oom hook_grants hook_reserve hook_returns hook_error y_hooks
do
    src="tests/c/$test.c"
    cc -std=c11 -O2 -I"$ref" "$src" "$ref/liblua.a" "${libs[@]}" -o "$work/ref"
    "$work/ref" >"$work/ref.out"
    cc -std=c11 -O2 -fsanitize=address -fno-omit-frame-pointer -Isrc/c_api/include \
        -c "$src" -o "$work/host.o"
    cc -Wl,--whole-archive "$rt" -Wl,--no-whole-archive "$work/host.o" "$lib" \
        "${libs[@]}" -o "$work/host"
    "$work/host" >"$work/rs.out"
    compare "$test"
done
