// Lua 5.5.1 lvm.c. The frame chain is the sole continuation for Lua calls.
mod code;
mod execute;
pub(in crate::core) mod numeric;
pub(crate) use execute::luaV_execute;
mod finish;
pub(crate) use finish::luaV_finishOp;

use crate::core::lstate::lua_State;
pub(crate) fn error(s: &mut lua_State, message: &[u8]) -> i32 {
    unsafe { crate::core::ldebug::run_error(s, message) }
}
pub(crate) fn memory(s: &mut lua_State) -> i32 {
    crate::core::lapi::oom(s)
}
pub(crate) fn bad(s: &mut lua_State) -> i32 {
    error(s, b"invalid bytecode")
}
