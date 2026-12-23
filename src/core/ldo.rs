// Stack relocation. Lua 5.5.1 ldo.c, strict-address branch.
use super::{
    lfunc::UpVal,
    lmem::Allocator,
    lstate::{CallInfo, ERRORSTACKSIZE, EXTRA_STACK, LUAI_MAXSTACK, StkId, lua_State},
};
use crate::defs::lobject::StackValue;
use std::cell::Cell;

/// The entire active stack graph is exclusively accessible. In the save
/// direction all addresses refer to base. On restore all offsets fit base.
/// There are no user calls or allocation between individual pointer changes.
unsafe fn convert<const SAVE: bool>(l: *mut lua_State, base: StkId) {
    unsafe {
        if SAVE {
            (*l).top.save(base);
            (*l).tbclist.save(base);
            CallInfo::save_chain((*l).ci, base);
        } else {
            (*l).top.restore(base);
            (*l).tbclist.restore(base);
            CallInfo::restore_chain((*l).ci, base);
        }
        UpVal::relocate::<SAVE>((*l).openupval, base);
    }
}

/// Contract: live initialized thread with all CI and open slots in its
/// stack allocation, ordered open and TBC lists, no outstanding stack
/// borrows. The allocator cannot reenter, unwind or perform a nonlocal
/// exit. The stop flag belongs to this VM and resides outside the stack.
/// Any caller retaining temporary slots must save their offsets first.
pub(super) unsafe fn luaD_reallocstack(
    l: *mut lua_State,
    alloc: Allocator,
    stop: &Cell<u8>,
    size: usize,
) -> bool {
    if size == 0 || (size > LUAI_MAXSTACK && size != ERRORSTACKSIZE) {
        return false;
    }
    let count = size + EXTRA_STACK;
    // SAFETY: all input pointers are live until the allocator is invoked.
    // Check all fallible conditions before storing the first offset.
    unsafe {
        let old = (*l).stack.ptr;
        let oldsize = (*l).stack_last.ptr.offset_from_unsigned(old);
        let oldcount = oldsize + EXTRA_STACK;
        if size < oldsize {
            let end = old.add(size);
            if (*l).top.ptr > end || (*l).tbclist.ptr >= end || !UpVal::fits((*l).openupval, end) {
                return false;
            }
            let mut frame = (*l).ci;
            while !frame.is_null() {
                if (*frame).top.ptr > end || (*frame).func.ptr >= end {
                    return false;
                }
                frame = (*frame).previous;
            }
        }
        let prior = stop.get();
        convert::<true>(l, old);
        stop.set(1);
        let new = alloc.resize(old, oldcount, count);
        stop.set(prior);
        if new.is_null() {
            // Failed realloc retains the old allocation. No emergency retry.
            convert::<false>(l, old);
            return false;
        }
        // Even an unchanged numerical address has new provenance.
        (*l).stack.ptr = new;
        convert::<false>(l, new);
        (*l).stack_last.ptr = new.add(size);
        for n in oldcount..count {
            new.add(n).write(StackValue::EMPTY)
        }
        true
    }
}
