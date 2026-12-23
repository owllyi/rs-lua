// Lua 5.5.1 lfunc.c. The base slot is the permanent end sentinel.
use super::{UpVal, lua_State};
use crate::core::{
    ldebug,
    ldo::{self, VmResult},
    lgc,
    lstate::StkId,
    ltm,
};
use crate::ffi::lua::{LUA_ERRRUN, LUA_TNIL};
const MAX_DELTA: usize = u16::MAX as usize;

/// Slot belongs to the active register window. Delta links live in
/// StackValue padding, not TValue, and survive normal register writes.
pub(crate) unsafe fn mark_close(l: *mut lua_State, slot: StkId) -> VmResult<()> {
    unsafe {
        let mut prev = (*l).tbclist.ptr;
        if slot <= prev || slot >= (*l).top.ptr {
            return Err(LUA_ERRRUN);
        }
        let v = (*slot).get();
        if !v.truth() {
            return Ok(());
        }
        if ltm::by_object(l, v, ltm::TM_CLOSE).tt == LUA_TNIL {
            return Err(ldebug::close_error(
                l,
                slot.offset_from_unsigned((*(*l).ci).func.ptr),
            ));
        }
        while slot.offset_from_unsigned(prev) > MAX_DELTA {
            prev = prev.add(MAX_DELTA);
            (*prev).delta = 0;
        }
        (*slot).delta = slot.offset_from_unsigned(prev) as u16;
        (*l).tbclist.ptr = slot;
        (*l).protected_through = (*l).protected_through.max(slot.addr());
        Ok(())
    }
}

/// The live list is in descending address order. No allocation or reentry
/// between unlinking the cell and restoring the collector invariant.
pub(crate) unsafe fn close_upvalues(l: *mut lua_State, level: StkId) {
    unsafe {
        while !UpVal::fits((*l).openupval, level) {
            let p = (*l).openupval;
            let value = UpVal::close(p);
            lgc::closed_upvalue(l, p, value);
        }
        if (*l).protected_through >= level.addr() {
            ldo::refresh_protection(l);
        }
    }
}

/// level is a non-sentinel slot on this thread. CLOSE may discard temporaries,
/// RETURN must preserve them. Error unwinding uses a separate error argument.
pub(crate) unsafe fn close(l: *mut lua_State, level: StkId, preserve: bool) -> VmResult<()> {
    unsafe { close_with(l, level, preserve, 0, true) }
}

pub(crate) unsafe fn close_with(
    l: *mut lua_State,
    level: StkId,
    preserve: bool,
    status: i32,
    yieldable: bool,
) -> VmResult<()> {
    unsafe {
        if level <= (*l).stack.ptr || level > (*l).top.ptr {
            return Err(LUA_ERRRUN);
        }
        let floor = level.offset_from_unsigned((*l).stack.ptr);
        close_upvalues(l, level);
        loop {
            let stack = (*l).stack.ptr;
            let node = (*l).tbclist.ptr;
            if node < stack.add(floor) {
                return Ok(());
            }
            if node >= (*l).top.ptr {
                return Err(LUA_ERRRUN);
            }
            let delta = usize::from((*node).delta);
            if delta == 0 || delta > node.offset_from_unsigned(stack) {
                return Err(LUA_ERRRUN);
            }
            let mut prev = node.sub(delta);
            while prev != stack && (*prev).delta == 0 {
                if prev.offset_from_unsigned(stack) < MAX_DELTA {
                    return Err(LUA_ERRRUN);
                }
                prev = prev.sub(MAX_DELTA);
            }
            // Pop before entering user code. A yield repeats the opcode
            // with the next pending slot, never this one.
            (*l).tbclist.ptr = prev;
            ldo::refresh_protection(l);
            if status != 0 {
                let index = node.offset_from_unsigned(stack) + 1;
                ldo::set_error(l, status, index);
            } else if !preserve {
                (*l).top.ptr = node.add(1)
            }
            // Lua 5.5.1 lfunc.c callclosemethod omits the second
            // argument entirely on normal exits, including CLOSEKTOP.
            let nargs = if status == 0 { 1 } else { 2 };
            let node = ldo::reserve(l, node, nargs + 1)?;
            let obj = (*node).get();
            let method = ltm::by_object(l, obj, ltm::TM_CLOSE);
            let top = (*l).top.ptr;
            (*top).set(method);
            (*top.add(1)).set(obj);
            if status != 0 {
                (*top.add(2)).set((*node.add(1)).get());
            }
            (*l).top.ptr = top.add(nargs + 1);
            ldo::ccall(l, nargs, 0, yieldable)?;
        }
    }
}
