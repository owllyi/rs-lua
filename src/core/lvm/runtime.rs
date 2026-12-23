// Lua 5.5.1 lvm.c. The frame chain is the sole continuation for Lua calls.
mod boundary;
mod code;
pub(in crate::core) use code::SavedPc;
mod effect;
mod execute;
pub(in crate::core) mod numeric;
mod window;
pub(in crate::core) use execute::luaV_execute;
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

pub(crate) unsafe fn concat_api(
    l: *mut lua_State,
    start: usize,
    n: usize,
) -> super::super::ldo::VmResult<()> {
    unsafe {
        if start.checked_add(n) != Some((*l).top_index()) || start < (*l).base_index() {
            return Err(crate::ffi::lua::LUA_ERRRUN);
        }
        if n == 0 {
            let Some(empty) = (*l).api_string(b"") else {
                return Err(memory(&mut *l));
            };
            (*l).push(empty);
        } else {
            crate::core::ltm::luaV_concat(l, n)?;
            // lapi.c checks GC only for positive counts, including n == 1.
            (*l).luaC_checkGC();
        }
        Ok(())
    }
}
