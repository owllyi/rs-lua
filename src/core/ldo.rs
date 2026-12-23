pub(super) const MAX_C_CALLS: u16 = 200;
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

use super::lstate::{FrameState, LuaFrame, Transfer};
use super::lvm::runtime::SavedPc;
use super::{lhooks, lresume, ltm};
use crate::defs::lobject::TValue;
use crate::ffi::lua::{LUA_ERRMEM, LUA_ERRRUN, LUA_MULTRET};

pub(super) type VmResult<T> = Result<T, i32>;

/// frame owns all slots at and above first. No caller-owned capture may
/// still alias a destination. Open cells are sorted by decreasing address.
#[inline]
pub(super) unsafe fn can_replace(l: *mut lua_State, first: StkId) -> bool {
    unsafe { (*l).tbclist.ptr < first && UpVal::fits((*l).openupval, first) }
}

/// Allocate the missing successor without exposing half an activation.
/// The active CI is stable, but its spare successors and stack may change
/// during emergency collection. Re-read both after that boundary.
pub(super) unsafe fn successor(l: *mut lua_State) -> VmResult<*mut CallInfo> {
    unsafe {
        let ci = (*l).ci;
        if !(*ci).next.is_null() {
            return Ok((*ci).next);
        }
        if (*l).nci == i32::MAX {
            return Err(LUA_ERRMEM);
        }
        let global = (*l).global;
        let mut next = CallInfo::extend(ci, (*global).alloc);
        if next.is_null() && (*global).gcstopem.get() == 0 {
            super::lgc::emergency(l);
            if !(*ci).next.is_null() {
                return Ok((*ci).next);
            }
            next = CallInfo::extend(ci, (*global).alloc);
        }
        if next.is_null() {
            return Err(LUA_ERRMEM);
        }
        (*l).nci += 1;
        Ok(next)
    }
}

/// Lua 5.5.1 luaD_growstack. Both callers check the ordinary stack
/// limit before requesting a new capacity.
pub(super) fn stack_growth(current: usize, need: usize) -> usize {
    (current + (current >> 1)).min(LUAI_MAXSTACK).max(need)
}

// luaD_errerr publishes its own message before crossing a protected
// boundary. The reserve for errors must never grow recursively.
unsafe fn error_in_handler(l: *mut lua_State) -> i32 {
    unsafe {
        let Some(msg) = (*l).api_string(b"error in error handling") else {
            return LUA_ERRMEM;
        };
        (*l).push(msg);
        crate::ffi::lua::LUA_ERRERR
    }
}

/// Return a relocated slot after reserving room above top. No slot
/// borrow or CI field reference can survive this call.
#[inline]
pub(super) unsafe fn reserve(l: *mut lua_State, slot: StkId, count: usize) -> VmResult<StkId> {
    unsafe {
        let last = (*l).stack_last.ptr;
        let top = (*l).top.ptr;
        if top <= last && last.offset_from_unsigned(top) > count {
            return Ok(slot);
        }
        grow_stack(l, slot, count)
    }
}

// luaD_growstack. Only a capacity miss needs to save and rebase the slot.
#[cold]
unsafe fn grow_stack(l: *mut lua_State, slot: StkId, count: usize) -> VmResult<StkId> {
    unsafe {
        let last = (*l).stack_last.ptr;
        let top = (*l).top.ptr;
        let stack = (*l).stack.ptr;
        let offset = slot.offset_from_unsigned(stack);
        let current = last.offset_from_unsigned(stack);
        if current > LUAI_MAXSTACK {
            return Err(error_in_handler(l));
        }
        let need = top.offset_from_unsigned(stack).saturating_add(count);
        let capacity = if need > LUAI_MAXSTACK {
            ERRORSTACKSIZE
        } else {
            stack_growth(current, need)
        };
        let g = (*l).global;
        if !luaD_reallocstack(l, (*g).alloc, &(*g).gcstopem, capacity) {
            return Err(LUA_ERRMEM);
        }
        if need > LUAI_MAXSTACK {
            return Err(super::ldebug::run_error(l, b"stack overflow"));
        }
        Ok((*l).stack.ptr.add(offset))
    }
}

/// Match tryfuncTM. Reserve first, then read the current metamethod.
/// The function and arguments are copied backwards to permit overlap.
unsafe fn expand_call(l: *mut lua_State, func: StkId, status: &mut u32) -> VmResult<StkId> {
    unsafe {
        let func = reserve(l, func, 1)?;
        let value = (*func).get();
        let method = ltm::by_object(l, value, ltm::TM_CALL);
        if method.tt == crate::ffi::lua::LUA_TNIL {
            return Err(super::ldebug::call_error(l, value));
        }
        let mut slot = (*l).top.ptr;
        while slot > func {
            StackValue::move_value(slot, slot.sub(1));
            slot = slot.sub(1);
        }
        (*l).top.ptr = (*l).top.ptr.add(1);
        (*func).set(method);
        if *status & 0xf00 == 0xf00 {
            return Err(super::ldebug::run_error(l, b"'__call' chain too long"));
        }
        *status += 1 << 8;
        Ok(func)
    }
}

pub(super) enum Call {
    // Target::install has already committed the new current CI.
    Lua(Installed),
    Host(usize),
}

/// Only installation can produce a successful frame transfer. This is
/// the same CI already committed in lua_State, not another owner.
pub(super) struct Installed(*mut CallInfo, *mut super::lfunc::LClosure);

impl Installed {
    pub(super) fn ci(&self) -> *mut CallInfo {
        self.0
    }

    /// Consume before the first hook. The function slot roots the closure
    /// and the transfer never carries a pointer into the relocatable stack.
    pub(super) fn into_frame(self) -> (*mut CallInfo, *mut super::lfunc::LClosure) {
        (self.0, self.1)
    }
}

struct Target {
    closure: *mut super::lfunc::LClosure,
    proto: *mut super::lfunc::RuntimeProto,
    program: super::lvm::validate::Program,
}

impl Target {
    // The live closure is rooted by its function slot. Growth cannot run
    // arbitrary callbacks. Successor allocation rechecks the slot below.
    unsafe fn get(cl: *mut super::lfunc::LClosure) -> VmResult<Self> {
        unsafe {
            let proto = (*cl).prototype;
            let program = super::lvm::validate::Program::published(&*proto).ok_or(LUA_ERRRUN)?;
            Ok(Self {
                closure: cl,
                proto,
                program,
            })
        }
    }

    /// No allocation between writing func and publishing ci. Caller reserved
    /// maxstacksize and verified closure identity after the last safepoint.
    #[inline(always)]
    unsafe fn install(
        self,
        l: *mut lua_State,
        ci: *mut CallInfo,
        func: StkId,
        status: u32,
    ) -> Call {
        unsafe {
            let p = &*self.proto;
            let base = func.add(1);
            (*ci).func.ptr = func;
            (*ci).top.ptr = base.add(p.slots as usize);
            (*ci).state = FrameState {
                lua: LuaFrame {
                    savedpc: SavedPc::start(&p.code),
                    program: self.program,
                    trap: 0,
                    nextraargs: 0,
                },
            };
            (*ci).transfer = Transfer { nres: 0 };
            (*ci).status = status;
            (*l).ci = ci;
            let mut top = (*l).top.ptr;
            while top < base.add(p.params as usize) {
                (*top).set_nil();
                top = top.add(1);
            }
            (*l).top.ptr = top;
            Call::Lua(Installed(ci, self.closure))
        }
    }
}

/// The low byte has exactly the encoding of CALL.C: 0 accepts all,
/// 1 discards, and k+1 requests k results. Only the API takes a signed
/// count. Tail replacement inherits the existing caller's demand.
#[derive(Clone, Copy)]
struct Demand(u8);

impl Demand {
    #[inline]
    fn from_host(wanted: i32) -> VmResult<Self> {
        if !(LUA_MULTRET..=250).contains(&wanted) {
            return Err(LUA_ERRRUN);
        }
        Ok(Self((wanted + 1) as u8))
    }

    #[inline]
    fn from_call(c: usize) -> VmResult<Self> {
        if c > 251 {
            return Err(LUA_ERRRUN);
        }
        Ok(Self(c as u8))
    }

    #[inline]
    fn installed(ci: &CallInfo) -> Self {
        Self(ci.status as u8)
    }

    #[inline]
    fn count(self, produced: usize) -> usize {
        match self.0 {
            0 => produced,
            k => usize::from(k - 1),
        }
    }

    /// Source is readable for n consecutive results. It can start at
    /// dest or above it, so forward moves preserve overlapping ranges.
    /// The caller has checked open captures and pending closes. Dest is
    /// writable for at least one slot if any results are requested.
    /// Check every larger span before writing.
    #[inline(always)]
    unsafe fn place(
        self,
        l: *mut lua_State,
        dest: StkId,
        source: StkId,
        n: usize,
    ) -> VmResult<StkId> {
        unsafe {
            let wanted = self.count(n);
            match wanted {
                0 => Ok(dest),
                1 => {
                    if n == 0 {
                        (*dest).set_nil();
                    } else {
                        StackValue::move_value(dest, source);
                    }
                    Ok(dest.add(1))
                }
                _ => {
                    if wanted > (*l).stack_last.ptr.offset_from_unsigned(dest) {
                        return Err(LUA_ERRRUN);
                    }
                    let copied = n.min(wanted);
                    for j in 0..copied {
                        StackValue::move_value(dest.add(j), source.add(j));
                    }
                    for j in copied..wanted {
                        (*dest.add(j)).set_nil();
                    }
                    Ok(dest.add(wanted))
                }
            }
        }
    }
}

/// The caller supplies a live function slot below top, and saves next PC.
#[inline(always)]
pub(super) unsafe fn prepare_call(l: *mut lua_State, func: StkId, c: usize) -> VmResult<Call> {
    unsafe { prepare::<false>(l, func, Demand::from_call(c)?, 0) }
}

pub(super) unsafe fn prepare_tailcall(
    l: *mut lua_State,
    func: StkId,
    delta: usize,
) -> VmResult<Call> {
    unsafe { prepare::<true>(l, func, Demand(0), delta) }
}

// Reentry and argument expansion must not leave a stack pointer live in
// the caller. A retry starts from the expanded slot, retaining call status.
enum Resolution {
    Retry(StkId),
    Returned(usize),
}

#[inline(never)]
unsafe fn resolve_other(l: *mut lua_State, func: StkId, status: &mut u32) -> VmResult<Resolution> {
    unsafe {
        if let Some(callback) = (*func).get().as_c_function() {
            let slot = reserve(l, func, crate::ffi::lua::LUA_MINSTACK)?;
            let index = slot.offset_from_unsigned((*l).stack.ptr);
            let ci = successor(l)?;
            let slot = (*l).stack.ptr.add(index);
            return lresume::invoke(l, ci, slot, callback, *status).map(Resolution::Returned);
        }
        expand_call(l, func, status).map(Resolution::Retry)
    }
}

#[inline(always)]
unsafe fn prepare<const TAIL: bool>(
    l: *mut lua_State,
    mut func: StkId,
    demand: Demand,
    delta: usize,
) -> VmResult<Call> {
    let mut status = u32::from(demand.0);
    unsafe {
        loop {
            if func >= (*l).top.ptr || !can_replace(l, func) {
                return Err(LUA_ERRRUN);
            }
            let v = (*func).get();
            if let Some(cl) = v.lua_closure() {
                let target = Target::get(cl)?;
                func = reserve(
                    l,
                    func,
                    ((*target.proto).slots as usize).saturating_sub(delta),
                )?;
                if TAIL {
                    let ci = (*l).ci;
                    let orig = (*ci).func.ptr;
                    if delta > orig.offset_from_unsigned((*l).stack.ptr) || func <= orig {
                        return Err(LUA_ERRRUN);
                    }
                    let dst = orig.sub(delta);
                    if !can_replace(l, dst) {
                        return Err(LUA_ERRRUN);
                    }
                    let n = (*l).top.ptr.offset_from_unsigned(func);
                    for j in 0..n {
                        StackValue::move_value(dst.add(j), func.add(j));
                    }
                    (*l).top.ptr = dst.add(n);
                    return Ok(target.install(l, ci, dst, (*ci).status | CallInfo::TAIL));
                }
                // An existing successor is already linked. Only allocating
                // one can trigger emergency GC and invalidate a stack address.
                let mut ci = (*(*l).ci).next;
                if ci.is_null() {
                    let index = func.offset_from_unsigned((*l).stack.ptr);
                    ci = successor(l)?;
                    func = (*l).stack.ptr.add(index);
                    if (*func).get().lua_closure() != v.lua_closure() {
                        continue;
                    }
                }
                return Ok(target.install(l, ci, func, status));
            }
            match resolve_other(l, func, &mut status)? {
                Resolution::Retry(slot) => func = slot,
                Resolution::Returned(n) => return Ok(Call::Host(n)),
            }
        }
    }
}

/// A completed return carries only the next Lua CI, never a stack address.
/// Only OP_CALL installs a non-FRESH Lua frame. Helper/host entries mark
/// FRESH before execution, and tail replacement preserves that bit.
pub(super) struct Returned(Option<std::ptr::NonNull<CallInfo>>);

impl Returned {
    #[inline]
    pub(super) fn resume(self) -> Option<*mut CallInfo> {
        self.0.map(std::ptr::NonNull::as_ptr)
    }

    /// Both frames are active. No call, hook or close may run between
    /// computing the result top and publishing the previous frame.
    #[inline(always)]
    unsafe fn commit(l: *mut lua_State, ci: *mut CallInfo, top: StkId) -> Self {
        unsafe {
            debug_assert_eq!((*l).ci, ci);
            let caller = (*ci).previous;
            debug_assert!(!caller.is_null());
            let status = (*ci).status;
            (*l).top.ptr = top;
            (*l).ci = caller;
            if status & (CallInfo::FRESH | CallInfo::C) != 0 {
                Self(None)
            } else {
                debug_assert!((*caller).is_lua());
                Self(std::ptr::NonNull::new(caller))
            }
        }
    }
}

/// RETURN0/1 without hooks. The installed function slot is writable even
/// with no free registers. Only padding beyond it needs a capacity test.
/// A present source is a verified register of this CI, valid until commit.
#[inline(always)]
pub(super) unsafe fn return_fixed(
    l: *mut lua_State,
    ci: *mut CallInfo,
    source: Option<StkId>,
) -> VmResult<Returned> {
    unsafe {
        debug_assert_eq!((*l).hookmask, 0);
        let dest = (*ci).func.ptr;
        if !can_replace(l, dest) {
            return Err(LUA_ERRRUN);
        }
        let demand = Demand::installed(&*ci);
        let top = demand.place(
            l,
            dest,
            source.unwrap_or(dest),
            usize::from(source.is_some()),
        )?;
        Ok(Returned::commit(l, ci, top))
    }
}

/// Commit a result range after hooks and pending closes. No borrowed
/// result references are retained during either operation.
pub(super) unsafe fn poscall(l: *mut lua_State, ci: *mut CallInfo, n: usize) -> VmResult<Returned> {
    unsafe {
        if (*l).ci != ci || (*ci).previous.is_null() {
            return Err(LUA_ERRRUN);
        }
        if (*ci).status & CallInfo::TBC != 0 {
            (*ci).transfer.nres = i32::try_from(n).map_err(|_| LUA_ERRRUN)?;
            (*ci).status |= CallInfo::CLSRET;
            super::lfunc::close(l, (*ci).func.ptr, true)?;
            (*ci).status &= !CallInfo::CLSRET;
        }
        if (*l).hookmask != 0 {
            lhooks::return_event(l, ci, n)?;
        }
        let dest = (*ci).func.ptr;
        let top = (*l).top.ptr;
        if top < dest || top.offset_from_unsigned(dest) < n || !can_replace(l, dest) {
            return Err(LUA_ERRRUN);
        }
        let demand = Demand::installed(&*ci);
        let last = (*l).stack_last.ptr;
        if dest > last || (dest == last && demand.count(n) != 0) {
            return Err(LUA_ERRRUN);
        }
        let new_top = demand.place(l, dest, top.sub(n), n)?;
        Ok(Returned::commit(l, ci, new_top))
    }
}

/// Enter from a VM helper or host boundary. A Lua-to-Lua OP_CALL
/// instead stays in the dispatch loop and never starts a fresh chain.
unsafe fn enter_call(l: *mut lua_State, nargs: usize, wanted: i32) -> VmResult<()> {
    unsafe {
        let top = (*l).top.ptr;
        let func = (*(*l).ci).func.ptr;
        if top <= func || nargs >= top.offset_from_unsigned(func) - 1 {
            return Err(LUA_ERRRUN);
        }
        match prepare::<false>(l, top.sub(nargs + 1), Demand::from_host(wanted)?, 0)? {
            Call::Host(_) => Ok(()),
            Call::Lua(active) => {
                (*active.ci()).status |= CallInfo::FRESH;
                super::lvm::runtime::luaV_execute(l, Some(active))
            }
        }
    }
}

/// Called during final traversal with the whole thread exclusively owned.
/// A failed shrink leaves the old allocation and all its links intact.
pub(super) unsafe fn shrink_stack(l: *mut lua_State) {
    unsafe {
        let mut limit = (*l).top.ptr;
        let mut ci = (*l).ci;
        while !ci.is_null() {
            limit = limit.max((*ci).top.ptr);
            ci = (*ci).previous;
        }
        let stack = (*l).stack.ptr;
        let used = (limit.offset_from_unsigned(stack) + 1).max(crate::ffi::lua::LUA_MINSTACK);
        let capacity = (*l).stack_last.ptr.offset_from_unsigned(stack);
        let g = (*l).global;
        if used <= LUAI_MAXSTACK && capacity > (used * 3).min(LUAI_MAXSTACK) {
            let _ = luaD_reallocstack(l, (*g).alloc, &(*g).gcstopem, (used * 2).min(LUAI_MAXSTACK));
        }
        (*l).nci -= CallInfo::release_spares((*l).ci, (*g).alloc, true) as i32;
    }
}

// ldo.c ccall. Only external recursion counts against nCcalls. Lua calls
// inside the dispatch loop continue to reuse the same interpreter entry.
pub(super) unsafe fn ccall(
    l: *mut lua_State,
    nargs: usize,
    wanted: i32,
    yieldable: bool,
) -> VmResult<()> {
    unsafe { ccall_with(l, nargs, wanted, yieldable, |rc| rc) }
}

// luaG_errormsg invokes a protected call's handler before luaD_rawrunprotected
// restores the entry depth. Keep the failing call charged until then.
unsafe fn ccall_with(
    l: *mut lua_State,
    nargs: usize,
    wanted: i32,
    yieldable: bool,
    on_error: impl FnOnce(i32) -> i32,
) -> VmResult<()> {
    unsafe {
        let prior = (*l).ncalls;
        let increment = if yieldable { 1 } else { 0x10001 };
        let next = prior
            .checked_add(increment)
            .ok_or_else(|| error_in_handler(l))?;
        (*l).ncalls = next;
        let result = checked_entry(l, nargs, wanted).map_err(on_error);
        (*l).ncalls = prior;
        result
    }
}

// Fresh coroutine entry is ccall with increment zero. lua_resume already
// charged the call, but the resulting depth still needs the same check.
pub(super) unsafe fn checked_entry(l: *mut lua_State, nargs: usize, wanted: i32) -> VmResult<()> {
    unsafe {
        let depth = (*l).ncalls & 0xffff;
        if depth >= 200 {
            reserve(l, (*l).top.ptr, 0)?;
        }
        match depth {
            200 => Err(super::ldebug::run_error(l, b"C stack overflow")),
            220.. => Err(error_in_handler(l)),
            _ => enter_call(l, nargs, wanted),
        }
    }
}
pub(super) unsafe fn call_yieldable(l: *mut lua_State, nargs: usize, wanted: i32) -> VmResult<()> {
    unsafe { ccall(l, nargs, wanted, true) }
}
pub(crate) unsafe fn luaD_call(l: *mut lua_State, nargs: i32, wanted: i32) -> i32 {
    if nargs < 0 {
        return LUA_ERRRUN;
    }
    unsafe { ccall(l, nargs as usize, wanted, false) }
        .err()
        .unwrap_or(0)
}

pub(crate) use luaD_call as luaD_callnoyield;

pub(super) unsafe fn set_error(l: *mut lua_State, status: i32, at: usize) {
    unsafe {
        let base = (*l).stack.ptr;
        let end = (*l).stack_last.ptr.add(EXTRA_STACK);
        assert!(at < end.offset_from_unsigned(base));
        let msg = if status == LUA_ERRMEM {
            let p = (*(*l).global).memerrmsg;
            if p.is_null() {
                TValue::NIL
            } else {
                TValue::object(p.cast())
            }
        } else if (*l).top.ptr > base {
            (*(*l).top.ptr.sub(1)).get()
        } else {
            TValue::NIL
        };
        (*base.add(at)).set(msg);
        (*l).top.ptr = base.add(at + 1);
    }
}

/// Pop each close node before invocation. A subsequent failure substitutes
/// its error and restarts at the next node, including nested close slots.
pub(super) unsafe fn close_protected(l: *mut lua_State, at: usize, mut status: i32) -> i32 {
    unsafe {
        let ci = (*l).ci;
        let allow = (*l).allowhook;
        loop {
            if at == 0 || at > (*l).top_index() {
                return LUA_ERRRUN;
            }
            let level = (*l).stack.ptr.add(at);
            let previous = (*l).tbclist();
            // Like luaD_closeprotected, each close attempt has its own
            // boundary. Process a new error while its failing frame is live.
            match lresume::protected(l, || {
                super::lfunc::close_with(l, level, false, status, false)
                    .map_err(|rc| handle_error(l, rc))
            }) {
                Ok(()) => return status,
                Err(rc) => {
                    if rc >= lresume::FORWARD {
                        return rc;
                    }
                    let progress = (*l).ci != ci || (*l).tbclist() != previous;
                    (*l).ci = ci;
                    (*l).allowhook = allow;
                    if !progress {
                        return rc;
                    }
                    status = rc;
                }
            }
        }
    }
}

pub(super) unsafe fn protected_noyield(l: *mut lua_State, n: usize, wanted: i32) -> VmResult<()> {
    unsafe { pcall(l, n, wanted, 0) }
}
pub(super) unsafe fn pcall(
    l: *mut lua_State,
    n: usize,
    wanted: i32,
    handler: isize,
) -> VmResult<()> {
    unsafe {
        let top = (*l).top_index();
        let at = top
            .checked_sub(n + 1)
            .filter(|&i| i >= (*l).base_index())
            .ok_or(LUA_ERRRUN)?;
        protected_at(l, at, handler, |l| {
            ccall_with(l, n, wanted, false, |rc| handle_error(l, rc))
        })
    }
}

#[cfg(feature = "rust-api")]
pub(crate) unsafe fn native_protected<T>(
    l: *mut lua_State,
    op: impl FnOnce(*mut lua_State) -> VmResult<T>,
) -> VmResult<T> {
    unsafe {
        protected_at(l, (*l).top_index(), 0, |l| {
            op(l).map_err(|rc| handle_error(l, rc))
        })
    }
}

// Like luaD_pcall, the protected operation owns any slots from at
// onwards. Restore the caller before running pending close methods.
unsafe fn protected_at<T>(
    l: *mut lua_State,
    at: usize,
    handler: isize,
    op: impl FnOnce(*mut lua_State) -> VmResult<T>,
) -> VmResult<T> {
    unsafe {
        let ci = (*l).ci;
        let allow = (*l).allowhook;
        let previous = (*l).errfunc;
        (*l).errfunc = handler;
        let mut result = lresume::protected(l, || op(l));
        if let Err(rc) = result
            && rc < lresume::FORWARD
        {
            (*l).ci = ci;
            (*l).allowhook = allow;
            let status = close_protected(l, at, rc);
            if status < lresume::FORWARD {
                set_error(l, status, at);
                shrink_stack(l);
            }
            result = Err(status);
        }
        (*l).errfunc = previous;
        result
    }
}
pub(crate) unsafe fn luaD_pcall(l: *mut lua_State, n: i32, wanted: i32, handler: i32) -> i32 {
    unsafe {
        if n < 0 {
            return LUA_ERRRUN;
        }
        let offset = if handler == 0 {
            0
        } else {
            let Some(index) = (*l).index(handler) else {
                return LUA_ERRRUN;
            };
            (index * size_of::<StackValue>()) as isize
        };
        pcall(l, n as usize, wanted, offset).err().unwrap_or(0)
    }
}
pub(crate) unsafe fn protected_call(l: *mut lua_State, n: i32, wanted: i32) -> i32 {
    unsafe { luaD_pcall(l, n, wanted, 0) }
}

#[cfg(feature = "c-api")]
pub(crate) unsafe fn luaD_unprotected(l: *mut lua_State, status: i32) {
    unsafe {
        let status = normalize_error(l, status);
        let final_status = lresume::reset(l, status);
        (*l).status = u8::try_from(final_status).unwrap_or(LUA_ERRRUN as u8);
    }
}

// luaG_errormsg runs before the failing frame is removed. Our inner
// interpreter propagates status values, so handle errors at the nearest
// protected boundary, never once per intervening host call.
pub(super) unsafe fn handle_error(l: *mut lua_State, mut rc: i32) -> i32 {
    unsafe {
        if rc != LUA_ERRRUN {
            return rc;
        }
        let depth = (*l).ncalls;
        while (*l).errfunc != 0 {
            let index = (*l).errfunc as usize / size_of::<StackValue>();
            let top = (*l).top_index();
            if index >= top || top == 0 || (*l).ncalls & 0xffff >= 219 {
                rc = error_in_handler(l);
                break;
            }
            let handler = (*l).slot(index);
            let arg = (*l).slot(top - 1);
            (*l).put(top - 1, handler);
            (*l).push(arg);
            match ccall(l, 1, 1, false) {
                Ok(()) => break,
                Err(LUA_ERRRUN) => (*l).ncalls += 1,
                Err(status) => {
                    rc = status;
                    break;
                }
            }
        }
        (*l).ncalls = depth;
        normalize_error(l, rc)
    }
}

// luaG_errormsg replaces nil after any message handler has seen the
// original object. Preserve the stack height for resume and panic.
pub(super) unsafe fn normalize_error(l: *mut lua_State, rc: i32) -> i32 {
    unsafe {
        let msg: &[u8] = if rc == LUA_ERRRUN
            && (*l).top_index() > 0
            && (*(*l).top.ptr.sub(1)).get().tt & 15 == 0
        {
            b"<no error object>"
        } else {
            return rc;
        };
        let Some(value) = (*l).api_string(msg) else {
            return LUA_ERRMEM;
        };
        // Reload top after allocating the message, which may move the stack.
        (*(*l).top.ptr.sub(1)).set(value);
        rc
    }
}
