// Lua 5.5.1 lvm.c luaV_finishOp. Called once after a yielding callee
// has returned, never for a hook suspended before instruction fetch.
use super::code::Code;
use crate::core::{ldo::VmResult, lstate::lua_State, ltm};
use crate::defs::lopcodes::*;
use crate::ffi::lua::LUA_ERRRUN;

pub(crate) unsafe fn luaV_finishOp(l: *mut lua_State) -> VmResult<()> {
    // SAFETY: the caller has restored the current frame. All slot pointers
    // below are derived from this allocation and expire before concat.
    unsafe {
        let ci = (*l).ci;
        if ci.is_null() || !(*ci).is_lua() {
            return Err(LUA_ERRRUN);
        }
        let func = (*ci).func.ptr;
        let cl = (*func).get().lua_closure().ok_or(LUA_ERRRUN)?;
        let p = (*cl).prototype;
        let mut code = Code::resume(&(*p).code, (*ci).state.lua.savedpc).ok_or(LUA_ERRRUN)?;
        let inst = code.previous(1).ok_or(LUA_ERRRUN)?;
        // These instructions have no pending stack operation. The interpreter
        // validates its register window on entry, after any relocating hook.
        if matches!(
            inst.op(),
            OP_TFORCALL | OP_CALL | OP_TAILCALL | OP_SETTABUP | OP_SETTABLE | OP_SETI | OP_SETFIELD
        ) {
            return Ok(());
        }
        let base = func.add(1);
        let top = (*l).top.ptr;
        let end = (*l).stack_last.ptr;
        let slots = usize::from((*p).slots);
        if top < base || top > end || slots > end.offset_from_unsigned(base) {
            return Err(LUA_ERRRUN);
        }
        let live = top.offset_from_unsigned(base);
        let a = inst.a();
        match inst.op() {
            OP_MMBIN | OP_MMBINI | OP_MMBINK | OP_UNM | OP_BNOT | OP_LEN | OP_GETTABUP
            | OP_GETTABLE | OP_GETI | OP_GETFIELD | OP_SELF => {
                let dst = if matches!(inst.op(), OP_MMBIN | OP_MMBINI | OP_MMBINK) {
                    code.previous(2).ok_or(LUA_ERRRUN)?.a()
                } else {
                    a
                };
                if dst >= slots || live == 0 {
                    return Err(LUA_ERRRUN);
                }
                let result = (*top.sub(1)).get();
                (*base.add(dst)).set(result);
                (*l).top.ptr = top.sub(1);
            }
            OP_LT | OP_LE | OP_LTI | OP_LEI | OP_GTI | OP_GEI | OP_EQ => {
                if live == 0 || code.fetch().ok_or(LUA_ERRRUN)?.op() != OP_JMP {
                    return Err(LUA_ERRRUN);
                }
                let cond = (*top.sub(1)).get().truth();
                (*l).top.ptr = top.sub(1);
                if cond != (inst.0 & 0x8000 != 0) {
                    (*ci).state.lua.savedpc = code.next_address()
                }
            }
            OP_CONCAT => {
                if a >= slots || live < a + 3 {
                    return Err(LUA_ERRRUN);
                }
                let result = (*top.sub(1)).get();
                (*top.sub(3)).set(result);
                (*l).top.ptr = top.sub(2);
                return ltm::luaV_concat(l, live - a - 2);
            }
            OP_CLOSE | OP_RETURN => {
                if inst.op() == OP_RETURN {
                    let n = usize::try_from((*ci).transfer.nres).map_err(|_| LUA_ERRRUN)?;
                    if a > slots || n > end.offset_from_unsigned(base) - a {
                        return Err(LUA_ERRRUN);
                    }
                    (*l).top.ptr = base.add(a + n);
                }
                code.jump(-1).ok_or(LUA_ERRRUN)?;
                (*ci).state.lua.savedpc = code.next_address();
            }
            _ => return Err(LUA_ERRRUN),
        }
        Ok(())
    }
}
