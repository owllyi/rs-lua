#![cfg(feature = "rust-api")]
use rs_lua::rust_api::{Lua, Result};

#[test]
fn resume_close_preserves_open_results_and_hook_pc() -> Result<()> {
    Lua::new()?.exec(include_str!("vm_frame_lifetime.lua"))
}

#[test]
fn open_upvalues_survive_stack_moves_close_and_orphan_collection() -> Result<()> {
    Lua::new()?.exec(include_str!("vm_open_upvalues.lua"))
}

#[test]
fn finalizer_can_resume_child_that_updates_parent_captures() -> Result<()> {
    Lua::new()?.exec(include_str!("vm_reentry.lua"))
}

#[test]
fn nested_resume_can_edit_the_finalizing_ancestor() -> Result<()> {
    Lua::new()?.exec(include_str!("vm_nested_debug.lua"))
}

#[test]
fn resumed_generic_for_fetches_the_loop_with_a_count_hook() -> Result<()> {
    Lua::new()?.exec(include_str!("vm_iteration.lua"))
}

#[test]
fn return_hook_sees_closed_variables_and_unpadded_results() -> Result<()> {
    Lua::new()?.exec(include_str!("vm_return.lua"))
}

#[test]
fn resumed_comparison_fetches_a_taken_jump_once() -> Result<()> {
    Lua::new()?.exec(include_str!("vm_compare.lua"))
}

#[test]
fn hidden_and_materialized_varargs_keep_nil_holes_and_object_identity() -> Result<()> {
    Lua::new()?.exec(include_str!("vm_varargs.lua"))
}

#[test]
fn open_lists_preserve_hash_keys_and_extended_batch_offsets() -> Result<()> {
    Lua::new()?.exec(include_str!("vm_lists.lua"))
}

#[test]
fn fetch_observes_call_then_line_across_varargs_and_tail_calls() -> Result<()> {
    Lua::new()?.exec(include_str!("vm_fetch.lua"))
}

#[test]
fn value_loads_shared_recursive_captures_and_global_redefinition() -> Result<()> {
    Lua::new()?.exec(include_str!("vm_values.lua"))
}

#[test]
fn arithmetic_pairs_and_resumed_concatenation_preserve_operands() -> Result<()> {
    Lua::new()?.exec(include_str!("vm_arith.lua"))
}

#[test]
fn table_forwarding_checks_the_last_target_and_preserves_self_on_yield() -> Result<()> {
    Lua::new()?.exec(include_str!("vm_tables.lua"))
}

#[test]
fn numeric_bounds_immediate_order_and_generic_close() -> Result<()> {
    Lua::new()?.exec(include_str!("vm_control.lua"))
}

#[test]
fn close_errors_unwind_before_the_next_method_and_preserve_identity() -> Result<()> {
    Lua::new()?.exec(include_str!("vm_close_boundary.lua"))
}

#[test]
fn debug_getinfo_rereads_the_function_after_option_gc() -> Result<()> {
    Lua::new()?.exec(include_str!("vm_debug_reread.lua"))
}

#[test]
fn recursive_self_close_returns_to_the_owner_once() -> Result<()> {
    Lua::new()?.exec(
        r#"
        local co, n
        n = 0
        co = coroutine.create(function()
          local token <close> = setmetatable({}, {__close = function()
            n = n + 1
            coroutine.close(co)
          end})
          coroutine.yield(20)
        end)
        local ok, value = coroutine.resume(co)
        assert(ok and value == 20)
        assert(coroutine.close(co))
        assert(n == 1 and coroutine.status(co) == "dead")
        assert(coroutine.close(co) and n == 1)
        "#,
    )
}

#[test]
fn numeric_for_reports_metatable_type_name() -> Result<()> {
    Lua::new()?.exec(
        r#"
        local obj = setmetatable({}, {__name = "Widget"})
        local success, msg = pcall(function() for i = obj, 2 do end end)
        assert(not success and msg:find("got Widget", 1, true))
        "#,
    )
}

#[test]
fn tail_calls_preserve_result_arity_and_yielded_arguments() -> Result<()> {
    Lua::new()?.exec(include_str!("vm_tail_results.lua"))
}

#[test]
fn suspended_lookup_commits_once_before_hook_rewrites_the_dynamic_call() -> Result<()> {
    Lua::new()?.exec(include_str!("v6_chain_events.lua"))
}

#[test]
fn installation_and_resume_retain_the_exact_closure_after_reentry() -> Result<()> {
    Lua::new()?.exec(include_str!("vm_activation.lua"))
}

#[test]
fn result_adjustment_matches_fixed_open_and_tail_returns() -> Result<()> {
    Lua::new()?.exec(include_str!("vm_result_contract.lua"))
}

#[test]
fn local_operations_and_yielded_metamethods_commit_once() -> Result<()> {
    Lua::new()?.exec(include_str!("vm_effects.lua"))
}

#[test]
fn captures_bracket_close_slots_across_growth_sweep_and_unwind() -> Result<()> {
    Lua::new()?.exec(include_str!("vm_stack_ownership.lua"))
}
