//! Cooperative continuations use stack indices and C function pointers.
//! With the native feature a thread may also retain one owned Rust step.
//! C jumps land in the innermost C guard. No native stack is suspended.
use super::{
    ldo::{MAX_C_CALLS, finish_call, luaD_ccall, public_status},
    lhooks::{self, Checkpoint},
    lstate::lua_State,
    lvm::runtime::{error, luaV_resume},
};
use crate::ffi::lua::*;
use std::{ffi::c_int, ptr::null_mut};

pub(super) const SELF_CLOSE: c_int = 0x201;
pub(super) const RECOVER: c_int = 0x202;
// An unprotected sibling transferred its error to a protected main thread.
// This status is only a request to return through outstanding Rust calls.
// It is neither an error of this coroutine nor a resumable suspension.
pub(crate) const FORWARD: c_int = 0x203;
#[derive(Clone, Copy)]
pub(super) enum Next {
    Lua,
    #[cfg(feature = "rust-api")]
    Native,
    Callback {
        k: Option<lua_KFunction>,
        ctx: isize,
        handler: Option<Option<std::num::NonZeroU32>>,
    },
    Closing(Result<usize, c_int>),
}
#[derive(Clone, Copy)]
pub(super) struct Activation {
    pub base: u32,
    pub func: u32,
    pub wanted: c_int,
    pub watermark: Checkpoint,
    pub next: Next,
}

#[derive(Default)]
pub(crate) struct Coroutine {
    running: bool,
    #[cfg(feature = "rust-api")]
    pub(crate) native_depth: u16,
    #[cfg(feature = "rust-api")]
    native_resume: bool,
    // Only the innermost activation can hold a pending Rust step. Calls
    // *from* synchronous Rust callbacks run behind a no-yield boundary.
    #[cfg(feature = "rust-api")]
    native_next: Option<crate::rust_api::Continuation>,
    // Native calls are inherited on each resume, not saved with Lua frames.
    pub(super) ncalls: u16,
    pub(super) blocked: u16,
    pub(super) protected: u16,
    pub(super) hook_yield: bool,
}
impl Coroutine {
    #[inline]
    pub(crate) fn active(&self) -> bool {
        self.running && self.blocked == 0
    }
    #[inline]
    pub(super) fn unprotected(&self) -> bool {
        // A synchronous lua_call (including a Lua hook) blocks yielding,
        // but only a protected call may unwind a failed resume's frames.
        self.running && self.protected == 0
    }
    #[cfg(feature = "rust-api")]
    fn clear_native(&mut self) {
        if let Some(next) = self.native_next.take() {
            crate::rust_api::drop_at_boundary(next);
        }
    }

    pub(super) fn release(&mut self) {
        #[cfg(feature = "rust-api")]
        self.clear_native();
        *self = Self::default()
    }
}

#[cfg(feature = "c-api")]
unsafe extern "C" {
    fn rs_invoke_k(l: *mut c_void, k: lua_KFunction, status: c_int, ctx: isize) -> c_int;
}

unsafe fn invoke_k(
    l: *mut lua_State,
    k: lua_KFunction,
    status: c_int,
    ctx: isize,
) -> Result<usize, c_int> {
    // SAFETY: the guard catches foreign transfers before this scope exits.
    unsafe {
        crate::core::active::scope(l, &[], || {
            #[cfg(not(feature = "c-api"))]
            {
                crate::ffi::bridge::callback_result(k(l, status, ctx))
            }
            #[cfg(feature = "c-api")]
            crate::ffi::bridge::callback_result(rs_invoke_k(l.cast(), k, status, ctx))
        })
    }
}

#[cfg(any(feature = "c-api", feature = "rust-api"))]
pub(crate) fn yieldable(s: &lua_State) -> bool {
    !std::ptr::eq(s, s.main) && s.co.blocked == 0
}

#[cfg(feature = "c-api")]
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn rs_yieldk(
    l: *mut lua_State,
    n: c_int,
    ctx: isize,
    k: Option<lua_KFunction>,
) -> c_int {
    let l = crate::core::active::resolve(l);
    unsafe { rs_yieldk_impl(l, n, ctx, k) }
}

pub(crate) unsafe fn rs_yieldk_impl(
    l: *mut lua_State,
    n: c_int,
    ctx: isize,
    k: Option<lua_KFunction>,
) -> c_int {
    let s = unsafe { &mut *l };
    if !s.co.active() || !s.calls.has_activation() {
        let msg: &[u8] = if s.main == l {
            b"attempt to yield from outside a coroutine"
        } else {
            b"attempt to yield across a C-call boundary"
        };
        return error(s, msg);
    }
    if n < 0 || n as usize > s.top - s.base {
        return error(s, b"invalid result count");
    }
    s.calls.transfer = n;
    if s.hooks.in_lua_hook(s.calls.len(), s.calls.frame()) {
        if n != 0 || k.is_some() {
            return error(s, b"invalid hook yield");
        }
        // A hook returns normally. trace() performs the transfer after
        // all events on this instruction have finished.
        s.co.hook_yield = true;
        s.status = LUA_YIELD;
        return LUA_OK;
    }
    s.set_next(Next::Callback {
        k,
        ctx,
        handler: None,
    });
    LUA_YIELD
}

#[cfg(feature = "c-api")]
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn rs_call(
    l: *mut lua_State,
    n: c_int,
    wanted: c_int,
    ctx: isize,
    k: Option<lua_KFunction>,
) -> c_int {
    let l = crate::core::active::resolve(l);
    unsafe { rs_call_impl(l, n, wanted, ctx, k) }
}

#[cfg(any(feature = "c-api", feature = "rust-api"))]
pub(crate) unsafe fn rs_call_impl(
    l: *mut lua_State,
    n: c_int,
    wanted: c_int,
    ctx: isize,
    k: Option<lua_KFunction>,
) -> c_int {
    let s = unsafe { &mut *l };
    if k.is_some() && s.co.active() && s.calls.has_activation() {
        s.set_next(Next::Callback {
            k,
            ctx,
            handler: None,
        });
        unsafe { luaD_ccall(l, n, wanted) }
    } else {
        s.co.blocked += 1;
        let status = unsafe { luaD_ccall(l, n, wanted) };
        unsafe {
            (*l).co.blocked -= 1;
        }
        status
    }
}

// A negative return requests a transfer to the current C guard. An
// immediate error in a yieldable protected call also enters its continuation.
#[cfg(feature = "c-api")]
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn rs_pcallk(
    l: *mut lua_State,
    n: c_int,
    wanted: c_int,
    errfunc: c_int,
    ctx: isize,
    k: Option<lua_KFunction>,
) -> c_int {
    let l = crate::core::active::resolve(l);
    unsafe { rs_pcallk_impl(l, n, wanted, errfunc, ctx, k) }
}

#[cfg(any(feature = "c-api", feature = "rust-api"))]
pub(crate) unsafe fn rs_pcallk_impl(
    l: *mut lua_State,
    n: c_int,
    wanted: c_int,
    errfunc: c_int,
    ctx: isize,
    k: Option<lua_KFunction>,
) -> c_int {
    let s = unsafe { &mut *l };
    if k.is_none() || !s.co.active() || !s.calls.has_activation() {
        let status = unsafe { super::ldo::luaD_pcall(l, n, wanted, errfunc) };
        // Self-close transfers to the outer resume/reset boundary. An
        // intervening protected call must not turn it into (false, msg).
        return if matches!(status, SELF_CLOSE | FORWARD) {
            -status
        } else {
            status
        };
    }
    let old = s.errfunc;
    s.errfunc = s.error_slot(errfunc);
    s.set_next(Next::Callback {
        k,
        ctx,
        handler: Some(old),
    });
    s.co.protected += 1;
    let status = unsafe { luaD_ccall(l, n, wanted) };
    if matches!(status, LUA_YIELD | SELF_CLOSE | FORWARD) {
        return -status;
    }
    let s = unsafe { &mut *l };
    s.co.protected -= 1;
    s.errfunc = old;
    s.set_next(Next::Callback {
        k,
        ctx,
        handler: None,
    });
    if status == LUA_OK {
        return LUA_OK;
    }
    s.restore_stack_limit();
    s.calls.transfer = public_status(status);
    -RECOVER
}

pub(super) unsafe fn recover(
    l: *mut lua_State,
    mut result: Result<usize, c_int>,
) -> Result<usize, c_int> {
    while result == Err(RECOVER) {
        let s = unsafe { &mut *l };
        let Next::Callback {
            k: Some(k), ctx, ..
        } = s.last_activation().next
        else {
            return Err(LUA_ERRERR);
        };
        let status = s.calls.transfer;
        result = unsafe { invoke_k(l, k, status, ctx) };
    }
    result
}

#[cfg(feature = "rust-api")]
pub(crate) fn suspend_native(
    s: &mut lua_State,
    count: usize,
    next: crate::rust_api::Continuation,
) -> c_int {
    // Results were encoded through the append-only writer. No Rust frame
    // can outlive its own callback or suspend a nested synchronous call.
    if !s.co.active()
        || !s.calls.has_activation()
        || s.co.native_depth != 0
        || s.co.native_next.is_some()
        || s.tbclist() >= s.base
    {
        crate::rust_api::drop_at_boundary(next);
        return error(s, b"attempt to yield across a C-call boundary");
    }
    // Retain just the yielded results. Inputs that need to survive must
    // be explicitly captured by the continuation, as owned values or roots.
    super::ldo::copy_results(s, s.base, count, LUA_MULTRET);
    s.co.native_next = Some(next);
    s.calls.transfer = count as c_int;
    s.set_next(Next::Native);
    LUA_YIELD
}

// Keep continuation handling out of the initial resume frame. Nested
// resumes must not reserve its scratch space until a thread has yielded.
#[inline(never)]
unsafe fn unroll(l: *mut lua_State, nargs: usize) -> c_int {
    let mut status = LUA_YIELD;
    loop {
        let s = unsafe { &mut *l };
        let f = *s.last_activation();
        let result = match f.next {
            Next::Lua if status <= LUA_YIELD => unsafe { luaV_resume(l, f.watermark.stop()) },
            Next::Lua => Err(status),
            #[cfg(feature = "rust-api")]
            Next::Native => {
                if status > LUA_YIELD {
                    s.co.clear_native();
                    Err(status)
                } else if let Some(next) = s.co.native_next.take() {
                    // A C resumer may leave old yielded values underneath
                    // its arguments. Never decode those as new inputs.
                    if s.top - s.base > nargs {
                        super::ldo::copy_results(s, s.base, nargs, LUA_MULTRET);
                    }
                    unsafe {
                        super::active::scope(l, &[], || crate::rust_api::resume_callback(l, next))
                    }
                } else {
                    Err(error(s, b"missing Rust continuation"))
                }
            }
            Next::Closing(previous) => {
                if status > LUA_YIELD {
                    Err(status)
                } else {
                    previous
                }
            }
            Next::Callback { k, ctx, handler } => {
                if let Some(old) = handler {
                    s.errfunc = old;
                    s.co.protected -= 1;
                }
                if status > LUA_YIELD && handler.is_none() {
                    Err(status)
                } else if let Some(k) = k {
                    let how = if status <= LUA_YIELD {
                        LUA_YIELD
                    } else {
                        s.restore_stack_limit();
                        public_status(status)
                    };
                    let r = unsafe { invoke_k(l, k, how, ctx) };
                    unsafe { recover(l, r) }
                } else {
                    Ok(nargs)
                }
            }
        };
        status = unsafe { finish_call(l, f, result) };
        let s = unsafe { &*l };
        if !s.calls.has_activation()
            || matches!(status, LUA_YIELD | SELF_CLOSE | FORWARD)
            || (status != LUA_OK && s.co.protected == 0)
        {
            return status;
        }
    }
}

/// The Rust resume API itself is a protected receiver. A C module may
/// raise on an unprotected sibling before there is a main-thread C guard.
/// Such a transfer must stop here, never at an older C callback.
#[cfg(feature = "rust-api")]
pub(crate) unsafe fn resume_native(
    l: *mut lua_State,
    from: *mut lua_State,
    n: c_int,
    results: *mut c_int,
) -> c_int {
    // SAFETY: the caller validated and pinned a nonrunning target. No
    // references into either VM stack survive the potentially reentrant call.
    unsafe { (*l).co.native_resume = true };
    let rc = unsafe { resume_thread(l, from, n, results) };
    let s = unsafe { &mut *l };
    s.co.native_resume = false;
    if rc == FORWARD {
        debug_assert!(s.status > LUA_YIELD);
        return s.status;
    }
    rc
}

#[cfg(feature = "rust-api")]
#[cfg(feature = "c-api")]
#[unsafe(no_mangle)]
unsafe extern "C" fn rs_native_receiver(l: *mut lua_State, main: *mut lua_State) -> c_int {
    let l = crate::core::active::resolve(l);
    let main = crate::core::active::resolve(main);
    let s = unsafe { &*l };
    (s.main == main && s.co.native_resume && s.co.running) as c_int
}

pub(crate) unsafe fn resume_thread(
    l: *mut lua_State,
    from: *mut lua_State,
    n: c_int,
    results: *mut c_int,
) -> c_int {
    let s = unsafe { &mut *l };
    if s.co.running || (s.status == LUA_OK && s.depth != 0) || from == l {
        s.top -= n as usize;
        return error(s, b"cannot resume non-suspended coroutine");
    }
    if (s.status == LUA_OK && s.top <= s.base + n as usize) || s.status > LUA_YIELD {
        s.top -= n as usize;
        return error(s, b"cannot resume dead coroutine");
    }
    let inherited = unsafe { from.as_ref() }.map_or(0, |parent| parent.co.ncalls);
    if inherited >= MAX_C_CALLS {
        s.top -= n as usize;
        return error(s, b"C stack overflow");
    }
    let suspended = s.status == LUA_YIELD;
    s.status = LUA_OK;
    s.co.running = true;
    s.caller = from;
    if suspended && s.co.hook_yield {
        s.top -= n as usize;
    }
    let mut status = if suspended {
        s.co.ncalls = inherited + 1;
        unsafe { unroll(l, n as usize) }
    } else {
        s.co.ncalls = inherited;
        unsafe { luaD_ccall(l, n, LUA_MULTRET) }
    };
    let s = unsafe { &mut *l };
    s.co.ncalls = inherited;
    s.co.running = false;
    if status == FORWARD {
        // The receiver already owns the only error copy. Preserve these
        // frames for inspection or explicit close, without reporting an
        // error or adding a result to an abandoned intermediate coroutine.
        s.caller = null_mut();
        s.co.ncalls = 0;
        unsafe { results.write(0) };
        return FORWARD;
    }
    if status == SELF_CLOSE {
        status = unsafe { reset(l) };
    }
    let s = unsafe { &mut *l };
    s.caller = null_mut();
    s.co.ncalls = 0;
    s.status = public_status(status);
    // Rust allocation failures already push the reserved result. Only
    // ordinary errors need an extra copy of the original thrown object.
    if s.status > LUA_YIELD && s.status != LUA_ERRMEM && s.top > s.base && s.reserve(1) {
        s.push(s.slot(s.top - 1));
    }
    let count = if s.status == LUA_YIELD {
        s.calls.transfer
    } else {
        (s.top - s.base) as c_int
    };
    unsafe {
        results.write(count);
    }
    s.status
}

unsafe fn close_level(l: *mut lua_State) -> Result<(), c_int> {
    let s = unsafe { &mut *l };
    let status = if s.status == LUA_YIELD {
        LUA_OK
    } else {
        s.status
    };
    s.base = 1;
    s.calls.reset();
    s.depth = 0;
    #[cfg(feature = "rust-api")]
    s.co.clear_native();
    s.co.blocked = 1;
    s.co.protected = 0;
    s.co.hook_yield = false;
    s.errfunc = None;
    s.status = LUA_OK;
    s.hooks.discard_frames();
    lhooks::restore(s, Default::default());
    // The host may have moved the result to its own thread already.
    if status == LUA_ERRMEM && (s.top == 1 || !s.slot(s.top - 1).raw_equal(s.heap.memerrmsg)) {
        s.push(s.heap.memerrmsg);
    }
    unsafe { super::lfunc::luaF_close(l, 1, crate::core::lfunc::CloseMode::Protected(status)) }
}

unsafe fn reset(l: *mut lua_State) -> c_int {
    // A __close method can itself close this coroutine. Return through
    // every active Rust frame before clearing frame indices again.
    // luaF_close has already unlinked the current variable.
    let mut result = unsafe { close_level(l) };
    while result == Err(SELF_CLOSE) {
        result = unsafe { close_level(l) };
    }
    let s = unsafe { &mut *l };
    s.co.blocked = 0;
    let status = if let Err(rc) = result {
        s.put(1, s.slot(s.top - 1));
        s.top = 2;
        public_status(rc)
    } else {
        s.top = 1;
        LUA_OK
    };
    s.restore_stack_limit();
    // A reset discards suspended activations. An embedding host may keep
    // the empty thread alive, so release its high-water storage now.
    s.calls.trim(s.alloc);
    s.trim_after_collection();
    status
}

#[cfg(feature = "c-api")]
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn rs_closethread(l: *mut lua_State, from: *mut lua_State) -> c_int {
    let l = crate::core::active::resolve(l);
    let from = crate::core::active::resolve(from);
    unsafe { rs_closethread_impl(l, from) }
}

#[cfg(any(feature = "c-api", feature = "rust-api"))]
pub(crate) unsafe fn rs_closethread_impl(l: *mut lua_State, from: *mut lua_State) -> c_int {
    unsafe { close_thread(l, from) }
}

#[cfg(any(feature = "c-api", feature = "rust-api"))]
pub(crate) unsafe fn close_thread(l: *mut lua_State, from: *mut lua_State) -> c_int {
    let inherited = unsafe { from.as_ref() }.map_or(0, |parent| parent.co.ncalls);
    let s = unsafe { &mut *l };
    if from == l && (s.co.running || s.depth != 0) {
        // SELF_CLOSE normally abandons the callback chain. A synchronous
        // Rust host can inspect an error and keep using its current frame,
        // so that frame must never be discarded from underneath the host.
        #[cfg(feature = "rust-api")]
        if s.co.native_depth != 0 {
            return -error(s, b"cannot close a coroutine across a Rust callback");
        }
        return -SELF_CLOSE;
    }
    s.caller = from;
    s.co.ncalls = inherited;
    let status = unsafe { reset(l) };
    unsafe {
        (*l).caller = null_mut();
        (*l).co.ncalls = 0;
    }
    status
}

#[cfg(feature = "c-api")]
#[unsafe(no_mangle)]
unsafe extern "C" fn rs_main_thread(l: *mut lua_State) -> *mut lua_State {
    let l = crate::core::active::resolve(l);
    unsafe { (&*l).main }
}

#[cfg(feature = "c-api")]
#[unsafe(no_mangle)]
unsafe extern "C" fn rs_has_protection(l: *mut lua_State) -> c_int {
    let l = crate::core::active::resolve(l);
    unsafe { ((*l).co.protected > 0) as c_int }
}

#[cfg(feature = "c-api")]
#[unsafe(no_mangle)]
unsafe extern "C" fn rs_resumed_by(l: *mut lua_State, parent: *mut lua_State) -> c_int {
    let l = crate::core::active::resolve(l);
    let parent = crate::core::active::resolve(parent);
    let s = unsafe { &*l };
    (s.co.running && s.caller == parent) as c_int
}

#[cfg(feature = "c-api")]
#[unsafe(no_mangle)]
unsafe extern "C" fn rs_copy_failure(
    l: *mut lua_State,
    receiver: *mut lua_State,
    relay: *mut c_int,
) -> c_int {
    let l = crate::core::active::resolve(l);
    let receiver = crate::core::active::resolve(receiver);
    // SAFETY: the C guard verified the common heap and protected target.
    // relay points to the caller's local integer until we return.
    unsafe { relay.write(FORWARD) };
    let child = unsafe { &*l };
    let target = unsafe { &mut *receiver };
    target.push(child.slot(child.top - 1));
    #[cfg(feature = "rust-api")]
    if target.co.native_resume {
        // Keep this error in the child for explicit close, just as for a
        // normal failed resume. Rust receives a checked Error after return.
        target.status = child.status;
        return FORWARD;
    }
    // The failing thread has already processed its error and close chain.
    // Forward the object without running the receiving thread’s handler.
    match child.status {
        LUA_ERRRUN => super::ldo::HANDLED,
        status => status,
    }
}

#[cfg(feature = "c-api")]
use std::ffi::c_void;
