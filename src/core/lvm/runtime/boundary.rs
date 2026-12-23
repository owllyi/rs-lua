// Non-local operations never borrow the dispatch cursor or return a
// stack address. Each entry takes the PC after the entire instruction.
// On reentry the caller must derive base and trap from the active frame.
use super::execute::check;
use crate::core::{
    ldo::{self, Call, VmResult},
    lfunc::{self, LClosure},
    lstate::{CallInfo, lua_State},
};
use crate::defs::lopcodes::Instruction;
use crate::ffi::lua::LUA_ERRRUN;

pub(super) enum Tail {
    Reused(ldo::Installed),
    Returned(ldo::Returned),
}

#[inline(never)]
pub(super) unsafe fn tail(
    l: *mut lua_State,
    i: Instruction,
    slots: usize,
    pc: super::SavedPc,
) -> VmResult<Tail> {
    unsafe {
        let ci = (*l).ci;
        let base = (*ci).func.ptr.add(1);
        let (a, b) = (i.a(), i.b());
        check(a < slots)?;
        let func = base.add(a);
        if b != 0 {
            check(a + b <= slots)?;
            (*l).top.ptr = func.add(b);
        }
        check((*l).top.ptr > func)?;
        (*ci).state.lua.savedpc = pc;
        if i.0 & 0x8000 != 0 {
            lfunc::close_upvalues(l, base);
        }
        check(ldo::can_replace(l, base))?;
        let delta = displacement(l, ci, i.c())?;
        match ldo::prepare_tailcall(l, func, delta)? {
            Call::Lua(active) => {
                debug_assert_eq!(ci, active.ci());
                debug_assert_eq!(ci, (*l).ci);
                Ok(Tail::Reused(active))
            }
            Call::Host(n) => {
                (*ci).func.ptr = (*ci).func.ptr.sub(delta);
                ldo::poscall(l, ci, n).map(Tail::Returned)
            }
        }
    }
}

#[inline(never)]
pub(super) unsafe fn return_values(
    l: *mut lua_State,
    i: Instruction,
    slots: usize,
    pc: super::SavedPc,
) -> VmResult<ldo::Returned> {
    unsafe {
        let ci = (*l).ci;
        let mut base = (*ci).func.ptr.add(1);
        let (a, b, c, k) = (i.a(), i.b(), i.c(), i.0 & 0x8000 != 0);
        check(a <= slots)?;
        let first = base.add(a);
        let n = if b == 0 {
            check((*l).top.ptr >= first)?;
            (*l).top.ptr.offset_from_unsigned(first)
        } else {
            check(a + b - 1 <= slots)?;
            b - 1
        };
        (*ci).state.lua.savedpc = pc;
        if k {
            (*ci).transfer.nres = n as i32;
            if (*l).top.ptr < (*ci).top.ptr {
                (*l).top.ptr = (*ci).top.ptr;
            }
            lfunc::close(l, base, true)?;
            base = (*ci).func.ptr.add(1);
        }
        check(ldo::can_replace(l, base))?;
        let delta = displacement(l, ci, c)?;
        (*ci).func.ptr = (*ci).func.ptr.sub(delta);
        let available = (*l).stack_last.ptr.offset_from_unsigned(base);
        check(a + n <= available)?;
        (*l).top.ptr = base.add(a + n);
        ldo::poscall(l, ci, n)
    }
}

#[inline(never)]
pub(super) unsafe fn closure(
    l: *mut lua_State,
    cl: *mut LClosure,
    i: Instruction,
    pc: super::SavedPc,
) -> VmResult<()> {
    unsafe {
        let ci = (*l).ci;
        let p = (*cl).prototype;
        let slots = usize::from((*p).slots);
        let a = i.a();
        check(a < slots)?;
        let child = (&(*p).children)
            .get(i.bx())
            .ok_or(LUA_ERRRUN)?
            .value()
            .proto()
            .ok_or(LUA_ERRRUN)?;
        (*ci).state.lua.savedpc = pc;
        (*l).top.ptr = (*ci).top.ptr;
        lfunc::push_closure(l, child, cl, a)?;
        let base = (*ci).func.ptr.add(1);
        (*l).top.ptr = base.add(a + 1);
        lua_State::check_gc(l);
        Ok(())
    }
}

#[inline(never)]
pub(super) unsafe fn table(
    l: *mut lua_State,
    i: Instruction,
    slots: usize,
    extra: usize,
    pc: super::SavedPc,
) -> VmResult<()> {
    unsafe {
        let ci = (*l).ci;
        let (a, b, k) = (i.a(), i.b(), i.0 & 0x8000 != 0);
        let log = b & 63;

        check(k == (extra != 0))?;
        let records = if log == 0 {
            0
        } else {
            1u32.checked_shl((log - 1) as u32).ok_or(LUA_ERRRUN)? as usize
        };
        let array = extra
            .checked_mul(1024)
            .and_then(|n| n.checked_add((i.0 >> 22) as usize))
            .ok_or(LUA_ERRRUN)?;
        (*ci).state.lua.savedpc = pc;
        check(a < slots)?;
        (*l).top.ptr = (*ci).func.ptr.add(a + 2);
        crate::core::ltable::runtime::new_table(l, a, array, records)?;
        Ok(())
    }
}

/// A vararg frame's restored function must lie strictly above the caller's
/// function slot. The loader also checks C against the prototype signature.
unsafe fn displacement(l: *mut lua_State, ci: *mut CallInfo, c: usize) -> VmResult<usize> {
    unsafe {
        let cl = (*(*ci).func.ptr).get().lua_closure().ok_or(LUA_ERRRUN)?;
        let p = (*cl).prototype;
        if (*p).flags & 1 == 0 {
            check(c == 0)?;
            return Ok(0);
        }
        check(c == usize::from((*p).params) + 1)?;
        let n = usize::try_from((*ci).state.lua.nextraargs).map_err(|_| LUA_ERRRUN)?;
        let delta = n.checked_add(c).ok_or(LUA_ERRRUN)?;
        let prev = (*ci).previous;
        check(!prev.is_null() && (*ci).func.ptr > (*prev).func.ptr)?;
        check(delta < (*ci).func.ptr.offset_from_unsigned((*prev).func.ptr))?;
        check((*prev).func.ptr >= (*l).stack.ptr)?;
        Ok(delta)
    }
}
