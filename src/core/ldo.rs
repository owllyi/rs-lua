use super::lresume::{Activation, FORWARD, Next, SELF_CLOSE};
use super::{lhooks, lstate::lua_State};
use crate::{defs::lobject::TValue, ffi::lua::*};
use std::{ffi::c_int, mem::MaybeUninit};

/// Suspended Lua and C callers, including re-entry through a hook.
/// Every object they own remains rooted below the current stack top.
#[derive(Clone, Copy, Default)]
pub(crate) struct CallInfo {
    // Indices are bounded by the stack limit or prototype code length.
    // Only offsets survive a relocating allocation.
    func: u32,
    base: u32,
    pc: u32,
    // lstate.h CallInfo.top, an exclusive stack offset. It includes
    // reservations, which never enlarge the bytecode operand window.
    top: u32,
    // Lua CallInfo.u2.nres remains live while __close can yield.
    pub nres: u32,
    // Lua's maxstacksize, zero for a host frame. The register limit
    // moves with base during VARARGPREP. Grants remain independent.
    slots: u8,
    // lstate.h CIST_NRESULTS encodes wanted + 1, including MULTRET.
    results: u8,
    callstatus: u8,
    pub extraargs: u8,
}

const _: () = assert!(super::lstate::LUAI_MAXSTACK + 1024 < u32::MAX as usize);

impl CallInfo {
    // lstate.h CIST_TAIL and CIST_HOOKYIELD belong to the activation.
    // Keep them in one byte, preserving the frame layout on LP64.
    const TAIL: u8 = 1;
    const HOOKYIELD: u8 = 2;

    pub(super) fn tail(&self) -> bool {
        self.callstatus & Self::TAIL != 0
    }
    pub(super) fn mark_hook_yield(&mut self) {
        self.callstatus |= Self::HOOKYIELD;
    }
    pub(super) fn take_hook_yield(&mut self) -> bool {
        let yielded = self.callstatus & Self::HOOKYIELD != 0;
        self.callstatus &= !Self::HOOKYIELD;
        yielded
    }

    fn host(func: usize, top: usize, extraargs: u8, wanted: c_int) -> Self {
        Self {
            func: func as u32,
            base: (func + 1) as u32,
            top: top as u32,
            extraargs,
            results: wanted.wrapping_add(1) as u8,
            ..Self::default()
        }
    }
    pub(crate) fn func(&self) -> usize {
        self.func as usize
    }
    pub(crate) fn base(&self) -> usize {
        self.base as usize
    }
    pub(super) fn slide_varargs(&mut self, base: usize) {
        // ltm.c buildhiddenargs moves both offsets after reserving
        // maxstacksize + 1. No hook runs before VARARGPREP completes.
        debug_assert_eq!(self.reserved_top(), self.limit());
        let base = u32::try_from(base).expect("stack offset");
        self.top += base - self.base;
        self.base = base;
    }
    pub(super) fn extend_top(&mut self, top: usize) {
        // Callers have already reserved the physical slots.
        self.top = self.top.max(u32::try_from(top).expect("stack offset"));
    }
    pub(crate) fn pc(&self) -> usize {
        self.pc as usize
    }
    pub(super) fn set_pc(&mut self, pc: usize) {
        self.pc = u32::try_from(pc).expect("prototype offset");
    }
    pub(super) fn wanted(&self) -> c_int {
        c_int::from(self.results) - 1
    }
    pub(crate) fn limit(&self) -> usize {
        if self.slots == 0 {
            0
        } else {
            self.base() + usize::from(self.slots)
        }
    }

    pub(super) fn reserved_top(&self) -> usize {
        self.top as usize
    }

    pub(super) fn visible_top(&self) -> usize {
        // A C frame's spare capacity is not part of its arguments or
        // results. A hook may only expose the registers of a Lua frame.
        if self.slots == 0 {
            0
        } else {
            self.reserved_top()
        }
    }
}

/// The two columns have independent depths. Lua-to-Lua calls save only a
/// caller. A yieldable host boundary can suspend even without a parent.
/// Neither column holds references into the movable value stack.
struct FrameSlot {
    ci: MaybeUninit<CallInfo>,
    activation: MaybeUninit<Activation>,
}

#[derive(Default)]
pub(crate) struct CallStack {
    // Equivalent to Lua's base_ci. Index zero is never heap-allocated.
    base_ci: CallInfo,
    data: *mut FrameSlot,
    capacity: u32,
    // Only this module can increase either length. Each such write
    // follows initialization of the corresponding slot.
    len: u32,
    activations: u32,
    // A yield count is consumed by resume_thread. A recovery status is
    // consumed by recover before the continuation can yield again.
    pub(super) transfer: c_int,
}
impl lua_State {
    /// Keep the retryable allocation separate from committing a frame.
    /// In particular, a failed growth cannot change the visible depth.
    #[inline]
    pub(crate) fn reserve_call(&mut self) -> Option<()> {
        if !self.calls.has_space() {
            self.try_alloc(|s| {
                let alloc = s.alloc;
                s.calls.grow(&alloc).then_some(())
            })?;
        }
        Some(())
    }

    #[inline]
    pub(super) fn next_ci(&mut self, ci: CallInfo) -> Option<()> {
        self.reserve_call()?;
        let call = &mut self.calls;
        // SAFETY: reserve_call left one free slot. Commit depth after
        // initialization, independently of the continuation column.
        unsafe { (*call.data.add(call.len())).ci.write(ci) };
        call.len += 1;
        Some(())
    }

    #[inline]
    pub(super) fn save_activation(&mut self, frame: Activation) -> Option<()> {
        if self.calls.activations == self.calls.capacity {
            self.try_alloc(|s| {
                let alloc = s.alloc;
                s.calls.grow(&alloc).then_some(())
            })?;
        }
        // SAFETY: growth succeeded. An activation write cannot invalidate
        // the caller column, even when the two depths are equal.
        unsafe {
            (*self.calls.data.add(self.calls.activations as usize))
                .activation
                .write(frame)
        };
        self.calls.activations += 1;
        Some(())
    }

    #[inline]
    pub(super) fn last_activation(&mut self) -> &mut Activation {
        assert!(self.calls.activations > 0);
        // SAFETY: the committed activation prefix is initialized and every
        // capacity change retains it. The borrow forbids a concurrent resize.
        unsafe {
            (*self.calls.data.add(self.calls.activations as usize - 1))
                .activation
                .assume_init_mut()
        }
    }

    #[inline]
    pub(super) fn set_next(&mut self, next: Next) {
        self.last_activation().next = next;
    }
    fn closing(&mut self) -> bool {
        self.calls.activations != 0 && matches!(self.last_activation().next, Next::Closing(_))
    }
}

impl CallStack {
    #[inline]
    pub(super) fn storage_bytes(&self) -> usize {
        self.capacity as usize * size_of::<FrameSlot>()
    }

    #[inline]
    pub(crate) fn len(&self) -> usize {
        self.len as usize
    }

    #[inline]
    pub(super) fn has_activation(&self) -> bool {
        self.activations != 0
    }

    pub(super) fn reset(&mut self) {
        self.len = 0;
        self.activations = 0;
        self.transfer = 0;
    }

    #[inline]
    pub(super) fn truncate(&mut self, depth: u32) {
        assert!(depth <= self.len);
        self.len = depth;
    }

    #[inline]
    fn live(&self) -> u32 {
        self.len.max(self.activations)
    }

    #[inline]
    pub(super) fn has_space(&self) -> bool {
        self.len < self.capacity
    }

    // Reserve before taking ownership of the next pending __gc. Running
    // the finalizer itself and making one nested call need two free frames.
    pub(super) fn reserve_finalizer(&mut self, alloc: &super::lmem::Allocator) -> bool {
        while self.capacity - self.len < 2 {
            if !self.grow(alloc) {
                return false;
            }
        }
        true
    }

    #[cold]
    fn grow(&mut self, alloc: &super::lmem::Allocator) -> bool {
        // Most suspended coroutines have only a Lua frame and a yield frame.
        let Some(cap) = self.capacity.checked_mul(2) else {
            return false;
        };
        let cap = cap.max(1);
        let data = unsafe { alloc.resize(self.data, self.capacity as usize, cap as usize) };
        if data.is_null() {
            return false;
        }
        self.data = data;
        self.capacity = cap;
        true
    }
    #[inline]
    fn ci_at(&self, depth: usize) -> &CallInfo {
        assert!(depth <= self.len());
        if depth == 0 {
            return &self.base_ci;
        }
        // SAFETY: depth d occupies initialized slot d-1. Exclusive
        // resizing retains this prefix and cannot overlap this borrow.
        unsafe { (*self.data.add(depth - 1)).ci.assume_init_ref() }
    }
    #[inline]
    pub(crate) fn frame(&self) -> CallInfo {
        *self.ci_at(self.len())
    }
    #[inline]
    pub(super) fn ci(&mut self) -> &mut CallInfo {
        if self.len == 0 {
            return &mut self.base_ci;
        }
        // SAFETY: same invariant as ci_at with an exclusive borrow.
        unsafe { (*self.data.add(self.len() - 1)).ci.assume_init_mut() }
    }
    pub fn get(&self, index: usize) -> Option<CallInfo> {
        (index < self.len()).then(|| *self.ci_at(index))
    }
    #[inline]
    pub(super) fn pop_frame(&mut self) {
        assert!(self.len > 0);
        self.len -= 1;
    }
    // Match luaE_shrinkCI after an error: retain every other spare frame
    // (including the first) for future protected calls. Full collections and
    // explicit resets can release the rest once the state is quiescent.
    pub(super) fn shrink_spare(&mut self, alloc: super::lmem::Allocator) {
        let live = self.live();
        // Shrinking a small spare block would make throwing an ordinary
        // error allocate again. Keep the same floor as a full collection.
        if self.capacity <= 16 {
            return;
        }
        let cap = live + (self.capacity - live).div_ceil(2);
        if cap < self.capacity {
            // SAFETY: all live frames fit, and no frame address survives
            // resizing. A failed shrink preserves the original allocation.
            let data = unsafe { alloc.resize(self.data, self.capacity as usize, cap as usize) };
            if !data.is_null() {
                self.data = data;
                self.capacity = cap;
            }
        }
    }

    // Frames are accessed by index. A failed shrink leaves the old buffer valid.
    pub(super) fn trim(&mut self, alloc: super::lmem::Allocator) {
        let live = self.live();
        if self.capacity > 3 * live.max(32) {
            let cap = (2 * live).max(16);
            let data = unsafe { alloc.resize(self.data, self.capacity as usize, cap as usize) };
            if !data.is_null() {
                self.data = data;
                self.capacity = cap;
            }
        }
    }
    pub fn release(&mut self, alloc: super::lmem::Allocator) {
        if self.capacity > 0 {
            unsafe {
                alloc.resize(self.data, self.capacity as usize, 0);
            }
        }
        *self = Self::default();
    }
}

fn fail(s: &mut lua_State, func: usize, code: c_int, obj: TValue) -> c_int {
    s.top = func;
    s.push(obj);
    code
}

/// Copy only live results, moving left in ascending order so overlapping
/// ranges keep their source values and the destination close links survive.
/// The caller chooses whether to pad to a result count or a frame limit.
#[inline]
pub(crate) fn copy_results(s: &mut lua_State, func: usize, actual: usize, wanted: c_int) {
    let count = match wanted {
        LUA_MULTRET => actual,
        n => actual.min(n as usize),
    };
    let src = s.top - actual;
    match count {
        0 => {}
        1 => s.put(func, s.slot(src)),
        _ => {
            for i in 0..count {
                s.put(func + i, s.slot(src + i))
            }
        }
    }
    s.top = func + count;
}

pub(super) fn moveresults(s: &mut lua_State, func: usize, actual: usize, wanted: c_int) {
    // Fixed zero/one-result calls never need a copy loop or a padding
    // pass. Read the live stack only after hooks and closes have finished.
    if wanted == 0 {
        s.top = func;
        return;
    }
    if wanted == 1 {
        let value = if actual == 0 {
            TValue::NIL
        } else {
            s.slot(s.top - actual)
        };
        s.put(func, value);
        s.top = func + 1;
        return;
    }
    copy_results(s, func, actual, wanted);
    if wanted != LUA_MULTRET && actual < wanted as usize {
        let end = func + wanted as usize;
        s.clear_slots(s.top, end);
        s.top = end;
    }
}

/// Resolve nested __call values before deciding between an iterative Lua
/// frame, a tail call or a protected host call. Lua reserves four bits
/// for the argument count introduced by these conversions.
#[cold]
pub(crate) fn tryfuncTM(s: &mut lua_State, func: usize) -> Result<(), c_int> {
    use super::ltm::TM_CALL;
    use super::lvm::runtime::error;
    for n in 0..=15 {
        // Both precall paths reserve space before looking up __call.
        s.check_stack(1)?;
        let obj = s.slot(func);
        let Some(tm) = s.luaT_gettmbyobj(obj, TM_CALL) else {
            return Err(super::ltm::type_error(
                s,
                obj,
                b"call",
                Some(lhooks::Operand::Call),
            ));
        };
        for at in (func..s.top).rev() {
            s.put(at + 1, s.slot(at))
        }
        s.top += 1;
        s.put(func, tm);
        if n == 15 {
            break;
        }
        if tm.tt & 15 == LUA_TFUNCTION {
            return Ok(());
        }
    }
    Err(error(s, b"'__call' chain too long"))
}

// An internal call may return through several Rust and C guards before
// reaching its protected boundary. One runtime error is transformed only
// once. The marker is consumed at that boundary and never exported.
pub(super) const HANDLED: c_int = 0x100 | LUA_ERRRUN;
pub(crate) fn public_status(code: c_int) -> c_int {
    if code == HANDLED { LUA_ERRRUN } else { code }
}
#[cold]
pub(super) unsafe fn luaG_errormsg(l: *mut lua_State) -> c_int {
    let s = unsafe { &mut *l };
    let at = s.top - 1;
    let obj = s.slot(at);
    if obj.tt == (LUA_VSHRSTR | 64) && obj.raw_equal(s.heap.memerrmsg) {
        // lua_error raised an existing object. Preserve this caller-owned
        // slot and supply the separate result normally pushed by memory().
        if s.co.unprotected() {
            s.push(obj);
        }
        return LUA_ERRMEM;
    }
    if let Some(slot) = s.errfunc {
        if let Err(status) = s.check_stack(1) {
            return status;
        }
        s.put(at, s.slot((slot.get() - 1) as usize));
        s.push(obj);
        s.co.blocked += 1;
        let status = unsafe { luaD_call(l, 1, 1) };
        unsafe {
            (*l).co.blocked -= 1;
        }
        if status != LUA_OK {
            return status;
        }
    }
    let s = unsafe { &mut *l };
    if s.slot(at).tt == LUA_TNIL {
        let Some(msg) = s.luaS_newlstr(b"<no error object>") else {
            s.put(at, s.heap.memerrmsg);
            return LUA_ERRMEM;
        };
        s.put(at, msg)
    }
    HANDLED
}

/// No protected boundary remains on this thread. A direct lua_error
/// bypassed finish_call, so normalize its object exactly once. Close
/// methods can replace both the error object and its status.
#[cfg(feature = "c-api")]
pub(crate) unsafe fn luaD_unprotected(l: *mut lua_State, mut status: c_int) {
    if status == LUA_ERRRUN {
        status = unsafe { luaG_errormsg(l) };
    }
    unsafe { (*l).status = public_status(status) };
    let final_status = unsafe { super::lresume::rs_closethread_impl(l, std::ptr::null_mut()) };
    unsafe { (*l).status = final_status };
}

pub(crate) unsafe fn luaD_pcall(
    l: *mut lua_State,
    nargs: c_int,
    wanted: c_int,
    errfunc: c_int,
) -> c_int {
    let s = unsafe { &mut *l };
    let old = s.errfunc;
    s.errfunc = s.error_slot(errfunc);
    let status = unsafe { protected_call(l, nargs, wanted) };
    unsafe { (*l).errfunc = old };
    status
}

// A load reader runs under the parser's protected boundary. Lua 5.5.1
// passes L->errfunc to luaD_pcall so the surrounding handler still applies.
pub(crate) unsafe fn protected_call(l: *mut lua_State, nargs: c_int, wanted: c_int) -> c_int {
    let s = unsafe { &mut *l };
    s.co.blocked += 1;
    s.co.protected += 1;
    let status = unsafe { luaD_call(l, nargs, wanted) };
    unsafe {
        (*l).co.protected -= 1;
        (*l).co.blocked -= 1;
        if status != LUA_OK {
            (*l).restore_stack_limit();
        }
    }
    public_status(status)
}
/// A synchronous native caller cannot keep a Rust or C stack frame across
/// a yield. This also applies when calling Lua from a line or count hook:
/// only the low-level hook itself may request suspension.
pub(crate) unsafe fn luaD_callnoyield(l: *mut lua_State, nargs: c_int, wanted: c_int) -> c_int {
    unsafe { (*l).co.blocked += 1 };
    let status = unsafe { luaD_ccall(l, nargs, wanted) };
    unsafe { (*l).co.blocked -= 1 };
    status
}

pub(crate) unsafe fn luaD_call(l: *mut lua_State, nargs: c_int, wanted: c_int) -> c_int {
    // The VM and the return-time close path can both be resumed.
    let s = unsafe { &mut *l };
    if s.co.active() && s.calls.frame().limit() == 0 && !s.closing() {
        return unsafe { luaD_callnoyield(l, nargs, wanted) };
    }
    unsafe { luaD_ccall(l, nargs, wanted) }
}

pub(super) const MAX_C_CALLS: u16 = 200;

/// Native re-entry consumes a C call until it returns or yields. The VM's
/// direct CALL and TAILCALL already run inside the current native entry.
pub(super) unsafe fn luaD_ccall(l: *mut lua_State, nargs: c_int, wanted: c_int) -> c_int {
    let s = unsafe { &mut *l };
    s.co.ncalls += 1;
    let status = if s.co.ncalls == MAX_C_CALLS || s.co.ncalls >= MAX_C_CALLS / 10 * 11 {
        unsafe { cstack_overflow(l, nargs) }
    } else {
        unsafe { luaD_call_tm(l, nargs, wanted) }
    };
    unsafe { (*l).co.ncalls -= 1 };
    status
}

/// The first overflow is an ordinary runtime error. Reserve another 10% of
/// the native call budget for its message handler, then stop without calling
/// the handler again if those calls overflow too.
#[cold]
unsafe fn cstack_overflow(l: *mut lua_State, nargs: c_int) -> c_int {
    let s = unsafe { &mut *l };
    let func = s.top - (nargs as usize + 1);
    if s.co.ncalls != MAX_C_CALLS {
        return if let Some(obj) = s.luaS_newlstr(b"error in error handling") {
            fail(s, func, LUA_ERRERR, obj)
        } else {
            fail(s, func, LUA_ERRMEM, s.heap.memerrmsg)
        };
    }
    let status = super::lvm::runtime::error(s, b"C stack overflow");
    let status = if status == LUA_ERRRUN {
        unsafe { luaG_errormsg(l) }
    } else {
        status
    };
    let s = unsafe { &mut *l };
    fail(s, func, status, s.slot(s.top - 1))
}

#[cold]
unsafe fn entry_error(l: *mut lua_State, func: usize, code: c_int) -> c_int {
    let status = if code == LUA_ERRRUN {
        unsafe { luaG_errormsg(l) }
    } else {
        code
    };
    let s = unsafe { &mut *l };
    if s.co.unprotected() {
        // No callee frame exists to unwind. check_stack and tryfuncTM
        // already left the error object above the original arguments.
        return status;
    }
    fail(s, func, status, s.slot(s.top - 1))
}

#[cold]
fn entry_memory(s: &mut lua_State, func: usize) -> c_int {
    if s.co.unprotected() {
        // Keep the original function and arguments rooted. The reserved
        // message doubles as the result to be moved out by the resumer.
        super::lvm::runtime::memory(s)
    } else {
        fail(s, func, LUA_ERRMEM, s.heap.memerrmsg)
    }
}

// Capture the host boundary without changing the VM. A failed stack or
// frame reserve must still report the caller's PC and original argument top.
fn host_boundary(s: &lua_State, func: usize, wanted: c_int, next: Next) -> Activation {
    Activation {
        base: s.base as u32,
        func: func as u32,
        wanted,
        watermark: lhooks::checkpoint(s),
        next,
    }
}

fn commit_activation(s: &mut lua_State, activation: Activation) -> Option<()> {
    if s.co.active() && s.save_activation(activation).is_none() {
        lhooks::leave(s, activation.watermark);
        s.base = activation.base as usize;
        return None;
    }
    s.depth += 1;
    Some(())
}

unsafe fn luaD_call_tm(l: *mut lua_State, nargs: c_int, wanted: c_int) -> c_int {
    let s = unsafe { &mut *l };
    let top = s.top;
    let func = top - (nargs as usize + 1);
    if s.slot(func).tt & 15 != LUA_TFUNCTION
        && let Err(code) = tryfuncTM(s, func)
    {
        return unsafe { entry_error(l, func, code) };
    }
    let extraargs = (s.top - top) as u8;
    let f = s.slot(func);
    if let Some(c) = f.as_c_function() {
        return unsafe { luaD_call_c(l, func, wanted, extraargs, c) };
    }
    let Some(cl) = f.lua_closure() else {
        let status = super::lvm::runtime::bad(s);
        // SAFETY: the protected entry still belongs to the original caller.
        return unsafe { entry_error(l, func, status) };
    };
    // SAFETY: the function slot roots the closure and prototype. Only the
    // copied layout crosses stack growth or emergency collection.
    let layout = super::ltm::FrameLayout::from(unsafe { &*(*cl).prototype });
    let activation = host_boundary(s, func, wanted, Next::Lua);
    // ldo.c luaD_precall installs the result contract on the active
    // frame even when execution will return through a host boundary.
    // The activation retains the full count for finish_call. All valid
    // Lua requests (-1..=MAXRESULTS) fit in the low byte.
    let results = wanted.wrapping_add(1) as u8;
    if let Err(status) = luaD_precall_lua(s, func, layout, results, extraargs) {
        // SAFETY: a failed precall cannot have installed a callee frame.
        return unsafe { entry_error(l, func, status) };
    }
    if commit_activation(s, activation).is_none() {
        s.top = top + usize::from(extraargs);
        return entry_memory(s, func);
    }
    // SAFETY: the prepared CI and arguments remain rooted. No state or
    // stack borrow survives execution or the subsequent result transfer.
    let result = unsafe { super::lvm::runtime::luaV_execute(l) };
    unsafe { finish_call(l, activation, result) }
}

/// CALL and TAILCALL have resolved __call and identified the C function.
/// Carry that value across preparation, keeping its closure rooted in the
/// original function slot. Stack growth cannot invalidate a function pointer.
pub(super) unsafe fn luaD_call_c(
    l: *mut lua_State,
    func: usize,
    wanted: c_int,
    extraargs: u8,
    c: lua_CFunction,
) -> c_int {
    let s = unsafe { &mut *l };
    if let Err(status) = s.check_stack(LUA_MINSTACK) {
        return unsafe { entry_error(l, func, status) };
    }
    let next = Next::Callback {
        k: None,
        ctx: 0,
        handler: None,
    };
    let activation = host_boundary(s, func, wanted, next);
    if s.next_ci(CallInfo::host(
        func,
        s.top + LUA_MINSTACK,
        extraargs,
        wanted,
    ))
    .is_none()
        || commit_activation(s, activation).is_none()
    {
        return entry_memory(s, func);
    }
    s.base = func + 1;
    let nargs = s.top - s.base;
    // No &mut lua_State and no pointer to a stack slot crosses this call.
    let result = unsafe { lhooks::call_c(l, c, nargs) };
    unsafe { finish_call(l, activation, result) }
}

/// A native return is observable only after every pending close succeeds.
/// This is also the completion path for resumed callbacks and suspended closes.
#[inline]
unsafe fn finish_c(l: *mut lua_State, func: usize, count: usize) -> Result<usize, c_int> {
    let s = unsafe { &mut *l };
    if s.tbclist() > func {
        if s.co.active() {
            s.set_next(Next::Closing(Ok(count)));
        }
        unsafe { super::lfunc::luaF_close(l, func + 1, crate::core::lfunc::CloseMode::KeepTop)? };
    }
    let s = unsafe { &*l };
    if s.hooks.returns() && count <= s.top - s.base {
        unsafe { lhooks::on_return(l, s.top - count, count)? };
    }
    Ok(count)
}

pub(super) unsafe fn finish_call(
    l: *mut lua_State,
    activation: Activation,
    mut result: Result<usize, c_int>,
) -> c_int {
    let Activation {
        base,
        func,
        wanted,
        watermark,
        ..
    } = activation;
    let (base, func) = (base as usize, func as usize);
    if let Ok(count) = result
        && unsafe { (*l).calls.frame().limit() == 0 }
    {
        result = unsafe { finish_c(l, func, count) };
    }
    if let Err(code @ (LUA_YIELD | SELF_CLOSE | FORWARD)) = result {
        return code;
    }
    if result == Err(LUA_ERRRUN) && unsafe { (*l).top } > func + 1 {
        result = Err(unsafe { luaG_errormsg(l) });
    }
    let s = unsafe { &mut *l };
    // An unprotected resume error preserves the failing stack. Pending
    // variables close only when the host explicitly closes this thread.
    if let Err(status) = result
        && s.co.unprotected()
    {
        return status;
    }
    if s.tbclist() > func {
        // A protected error unwinds to its caller *before* running __close.
        // Keep the slots rooted, but hide abandoned frames from debug APIs.
        // A suspended closer may have already restored this checkpoint.
        if result.is_err() && s.calls.len() >= watermark.stop() {
            lhooks::leave(s, watermark);
            s.base = base;
        }
        if s.co.active() {
            s.set_next(Next::Closing(result));
        }
        if let Err(status) = unsafe {
            super::lfunc::luaF_close(
                l,
                func + 1,
                result.err().map_or(
                    crate::core::lfunc::CloseMode::KeepTop,
                    crate::core::lfunc::CloseMode::Protected,
                ),
            )
        } {
            if matches!(status, LUA_YIELD | SELF_CLOSE | FORWARD)
                || unsafe { (*l).co.unprotected() }
            {
                return status;
            }
            result = Err(status)
        }
    } else if !s.openupval.is_null() {
        s.luaF_closeupval(func + 1)
    }
    let s = unsafe { &mut *l };
    if s.co.active() {
        assert!(s.calls.has_activation());
        s.calls.activations -= 1;
    }
    // luaD_poscall moves results while the returning frame is current.
    // A Lua host boundary may already have popped its Lua frame. Keep
    // the full requested count on Activation for this case and resumes.
    let moved = if let Ok(count) = result
        && count < s.top - func
    {
        moveresults(s, func, count, wanted);
        true
    } else {
        false
    };
    if result.is_ok() || s.calls.len() >= watermark.stop() {
        lhooks::leave(s, watermark);
        s.base = base;
    }
    s.depth -= 1;
    match result {
        Ok(_) if moved => LUA_OK,
        Ok(_) => fail(s, func, LUA_ERRRUN, TValue::NIL),
        Err(status) => {
            let obj = if s.top > func + 1 {
                s.slot(s.top - 1)
            } else {
                TValue::NIL
            };
            fail(s, func, status, obj)
        }
    }
}

#[cfg(feature = "stack-probe")]
#[cfg_attr(feature = "c-api", unsafe(no_mangle))]
unsafe extern "C" fn rs_test_resetci(l: *mut lua_State) -> bool {
    let l = crate::core::active::resolve(l);
    // SAFETY: synchronous probe. Frames are indices, and only inactive
    // storage may be removed. A failed resize leaves the old block intact.
    let s = unsafe { &mut *l };
    let alloc = s.alloc;
    let calls = &mut s.calls;
    let live = calls.live();
    if live == calls.capacity {
        return true;
    }
    if live == 0 {
        calls.release(alloc);
        return true;
    }
    let data = unsafe { alloc.resize(calls.data, calls.capacity as usize, live as usize) };
    if data.is_null() {
        return false;
    }
    calls.data = data;
    calls.capacity = live;
    true
}

/// Isolate a synchronous native operation that may invoke a metamethod.
/// No outer Lua message handler can intercept a failure returned to Rust.
#[cfg(feature = "rust-api")]
pub(crate) unsafe fn native_protected<T>(
    l: *mut lua_State,
    op: impl FnOnce(*mut lua_State) -> Result<T, c_int>,
) -> Result<T, c_int> {
    let s = unsafe { &mut *l };
    let handler = s.errfunc.take();
    s.co.blocked += 1;
    s.co.protected += 1;
    let result = op(l);
    let s = unsafe { &mut *l };
    s.co.protected -= 1;
    s.co.blocked -= 1;
    s.errfunc = handler;
    if result.is_err() {
        s.restore_stack_limit();
    }
    result.map_err(public_status)
}

// Lua 5.5.1 ldo.c, luaD_precall. Both host and VM calls first grow the
// value stack, then install a fresh frame, and finally supply missing nils.
pub(super) fn luaD_precall_lua(
    s: &mut lua_State,
    func: usize,
    layout: super::ltm::FrameLayout,
    results: u8,
    extraargs: u8,
) -> Result<(), c_int> {
    use super::lvm::runtime::{bad, memory};
    let base = func + 1;
    if layout.slots == 0 || layout.params > layout.slots || s.top < base {
        return Err(bad(s));
    }
    s.check_stack(layout.slots as usize)?;
    let ci = CallInfo {
        func: func as u32,
        base: base as u32,
        top: (base + layout.slots as usize) as u32,
        slots: layout.slots,
        results,
        extraargs,
        ..CallInfo::default()
    };
    s.next_ci(ci).ok_or_else(|| memory(s))?;
    s.base = base;
    while s.top < base + layout.params as usize {
        s.push(TValue::NIL);
    }
    Ok(())
}

// luaD_pretailcall keeps the caller's result contract and reuses its CI.
// Only stack offsets and the copied layout survive the reserve. No writes
// to the outgoing function, arguments or PC are allowed on failure.
pub(super) fn luaD_pretailcall(
    s: &mut lua_State,
    from: usize,
    layout: super::ltm::FrameLayout,
) -> Result<(), c_int> {
    use super::lvm::runtime::bad;
    let ci = s.calls.frame();
    let base = ci.func() + 1;
    if layout.slots == 0
        || layout.params > layout.slots
        || from >= s.top
        || from < ci.base()
        || base > ci.base()
    {
        return Err(bad(s));
    }
    // C computes a signed fsize - delta. The hidden vararg displacement
    // may already cover the new frame, even for a very small callee.
    let delta = ci.base() - base;
    let slots = layout.slots as usize;
    if slots >= delta {
        s.check_stack(slots - delta)?;
    }
    let width = s.top - from;
    for j in 0..width {
        s.put(ci.func() + j, s.slot(from + j));
    }
    s.top = ci.func() + width;
    while s.top < base + layout.params as usize {
        s.push(TValue::NIL);
    }
    *s.calls.ci() = CallInfo {
        func: ci.func,
        base: base as u32,
        top: (base + layout.slots as usize) as u32,
        slots: layout.slots,
        results: ci.results,
        callstatus: ci.callstatus | CallInfo::TAIL,
        extraargs: ci.extraargs,
        ..CallInfo::default()
    };
    s.base = base;
    Ok(())
}
