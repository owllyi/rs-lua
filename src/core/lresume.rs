// Lua 5.5.1 ldo.c and lapi.c, coroutine and continuation boundaries.
// The thread owns all suspended state. Only synchronous protection records
// point into the host stack and all such records are removed on return.
use super::{
    active, ldebug,
    ldo::{self, VmResult},
    lfunc, lhooks,
    lstate::{CallInfo, FrameState, HostFrame, StkId, Transfer, lua_State},
    lvm::runtime,
};
use crate::{
    defs::lobject::StackValue,
    ffi::{bridge, lua::*},
};
use std::ptr::null_mut;

pub(crate) const FORWARD: i32 = 0x100;
const RECOVERY: u32 = 7 << 12;

#[cfg(feature = "rust-api")]
#[derive(Default)]
pub(crate) struct Native {
    next: Option<crate::rust_api::Continuation>,
    pub(crate) depth: u32,
    receiver: bool,
}
#[cfg(feature = "rust-api")]
impl Drop for Native {
    fn drop(&mut self) {
        if let Some(next) = self.next.take() {
            crate::rust_api::drop_at_boundary(next)
        }
    }
}

struct Boundary {
    // A transferred error has already gone through the throwing thread.
    // Scope this to the synchronous receiver, never to the whole thread.
    #[cfg(feature = "c-api")]
    received_error: bool,
    #[cfg(feature = "c-api")]
    prior: *mut Boundary,
    #[cfg(feature = "c-api")]
    from: *mut lua_State,
}
struct Restore(*mut lua_State, *mut Boundary);
impl Drop for Restore {
    fn drop(&mut self) {
        unsafe { (*self.0).error_boundary = self.1.cast() }
    }
}
unsafe fn boundary<T>(l: *mut lua_State, from: *mut lua_State, f: impl FnOnce() -> T) -> T {
    unsafe {
        let prior = (*l).error_boundary.cast::<Boundary>();
        #[cfg(not(feature = "c-api"))]
        let _ = from;
        let mut entry = Boundary {
            #[cfg(feature = "c-api")]
            prior,
            #[cfg(feature = "c-api")]
            from,
            #[cfg(feature = "c-api")]
            received_error: false,
        };
        (*l).error_boundary = (&raw mut entry).cast();
        let guard = Restore(l, prior);
        let result = active::scope(l, &[], f);
        drop(guard);
        result
    }
}
pub(super) unsafe fn protected<T>(l: *mut lua_State, f: impl FnOnce() -> T) -> T {
    unsafe { boundary(l, null_mut(), f) }
}
#[cfg(feature = "c-api")]
pub(super) unsafe fn take_received_error(l: *mut lua_State) -> bool {
    // SAFETY: boundary installs a live stack record until Restore runs.
    // No callback or stack movement occurs between lookup and consumption.
    unsafe {
        let b = (*l).error_boundary.cast::<Boundary>();
        !b.is_null() && std::mem::take(&mut (*b).received_error)
    }
}

pub(crate) fn yieldable(s: &lua_State) -> bool {
    s.ncalls >> 16 == 0
}

unsafe fn finish(l: *mut lua_State, ci: *mut CallInfo, n: usize) -> VmResult<usize> {
    unsafe {
        if (*l).ci != ci || n > (*l).top_index().saturating_sub((*l).base_index()) {
            return Err(LUA_ERRRUN);
        }
        ldo::poscall(l, ci, n)?;
        Ok(n)
    }
}

/// The prepared frame and function are rooted and LUA_MINSTACK has been
/// reserved. No slot reference survives hook execution or foreign entry.
pub(super) unsafe fn invoke(
    l: *mut lua_State,
    ci: *mut CallInfo,
    func: StkId,
    f: lua_CFunction,
    status: u32,
) -> VmResult<usize> {
    unsafe {
        (*ci).func.ptr = func;
        (*ci).top.ptr = (*l).top.ptr.add(LUA_MINSTACK);
        (*ci).state = FrameState {
            host: HostFrame {
                k: None,
                ctx: 0,
                old_errfunc: 0,
            },
        };
        (*ci).transfer = Transfer { nres: 0 };
        (*ci).status = status | CallInfo::C;
        (*l).ci = ci;
        if (*l).hookmask & 1 != 0 {
            let n = (*l).top.ptr.offset_from_unsigned(func) - 1;
            lhooks::event(l, 0, -1, 1, n as i32)?;
        }
        #[cfg(feature = "rust-api")]
        if let Some(cb) = (*(*ci).func.ptr).get().native_callback() {
            let n = active::scope(l, &[], || crate::rust_api::invoke(l, cb))?;
            return finish(l, ci, n);
        }
        #[cfg(all(feature = "rust-api", feature = "c-api"))]
        if let Some(body) = crate::libs::builtin::resolve(f) {
            // SAFETY: the installed frame roots the operands. Only synchronous
            // Rust bodies returning status are registered. Nested C calls
            // still enter the foreign guard through their own activation.
            let n = body(l)?;
            return finish(l, ci, n as usize);
        }
        let n = bridge::invoke_c(l, f)?;
        finish(l, ci, n)
    }
}

#[cfg(feature = "c-api")]
unsafe extern "C" {
    #[expect(improper_ctypes, reason = "C sees lua_State only through opaque pointers, never by value")]
    fn rs_invoke_k(l: *mut lua_State, k: lua_KFunction, status: i32, ctx: isize) -> i32;
}
unsafe fn continuation(l: *mut lua_State, ci: *mut CallInfo, status: i32) -> VmResult<usize> {
    unsafe {
        let host = (*ci).state.host;
        let k = host.k.ok_or(LUA_ERRRUN)?;
        active::scope(l, &[], || {
            #[cfg(feature = "c-api")]
            let n = rs_invoke_k(l, k, status, host.ctx);
            #[cfg(not(feature = "c-api"))]
            let n = k(l, status, host.ctx);
            bridge::callback_result(n)
        })
    }
}

#[cfg_attr(feature = "c-api", unsafe(export_name = "rs_yieldk"))]
pub(crate) unsafe extern "C" fn rs_yieldk_impl(
    l: *mut lua_State,
    n: i32,
    ctx: isize,
    k: Option<lua_KFunction>,
) -> i32 {
    unsafe {
        if n < 0 || n as usize > (*l).top_index().saturating_sub((*l).base_index()) {
            return LUA_ERRRUN;
        }
        if !yieldable(&*l) {
            return ldebug::run_error(
                l,
                if l == (*(*l).global).mainthread {
                    b"attempt to yield from outside a coroutine"
                } else {
                    b"attempt to yield across a C-call boundary"
                },
            );
        }
        let ci = (*l).ci;
        if (*ci).is_lua() && (n != 0 || k.is_some() || (*ci).status & CallInfo::HOOKED == 0) {
            return LUA_ERRRUN;
        }
        (*l).status = LUA_YIELD as u8;
        (*ci).transfer.nyield = n;
        if (*ci).is_lua() {
            return LUA_OK;
        }
        (*ci).state.host.k = k;
        (*ci).state.host.ctx = ctx;
        LUA_YIELD
    }
}
#[cfg(feature = "rust-api")]
pub(crate) fn suspend_native(
    s: &mut lua_State,
    n: usize,
    next: crate::rust_api::Continuation,
) -> i32 {
    let status = unsafe { rs_yieldk_impl(s, n as i32, 0, None) };
    if status == LUA_YIELD {
        s.native.next = Some(next)
    } else {
        crate::rust_api::drop_at_boundary(next)
    }
    status
}

unsafe fn adjust(l: *mut lua_State, wanted: i32) {
    unsafe {
        let ci = (*l).ci;
        if wanted == LUA_MULTRET && (*ci).top.ptr < (*l).top.ptr {
            (*ci).top.ptr = (*l).top.ptr
        }
    }
}

#[cfg_attr(feature = "c-api", unsafe(export_name = "rs_call"))]
pub(crate) unsafe extern "C" fn rs_call_impl(
    l: *mut lua_State,
    n: i32,
    wanted: i32,
    ctx: isize,
    k: Option<lua_KFunction>,
) -> i32 {
    unsafe {
        if n < 0 {
            return LUA_ERRRUN;
        }
        let ci = (*l).ci;
        let can = k.is_some() && yieldable(&*l) && !(*ci).is_lua();
        if can {
            (*ci).state.host.k = k;
            (*ci).state.host.ctx = ctx;
        }
        if let Err(rc) = ldo::ccall(l, n as usize, wanted, can) {
            return rc;
        }
        adjust(l, wanted);
        LUA_OK
    }
}

#[cfg_attr(feature = "c-api", unsafe(export_name = "rs_pcallk"))]
pub(crate) unsafe extern "C" fn rs_pcallk_impl(
    l: *mut lua_State,
    n: i32,
    wanted: i32,
    handler: i32,
    ctx: isize,
    k: Option<lua_KFunction>,
) -> i32 {
    unsafe {
        let ci = (*l).ci;
        if n < 0 || n as usize >= (*l).top_index().saturating_sub((*l).base_index()) {
            return LUA_ERRRUN;
        }
        if k.is_none() || !yieldable(&*l) || (*ci).is_lua() {
            let status = ldo::luaD_pcall(l, n, wanted, handler);
            if status >= FORWARD {
                return -status;
            }
            adjust(l, wanted);
            return status;
        }
        let offset = if handler == 0 {
            0
        } else {
            let Some(index) = (*l).index(handler) else {
                return LUA_ERRRUN;
            };
            (index * size_of::<StackValue>()) as isize
        };
        let func = (*l).top_index() - n as usize - 1;
        (*ci).state.host = HostFrame {
            k,
            ctx,
            old_errfunc: (*l).errfunc,
        };
        (*ci).transfer.funcidx = (func * size_of::<StackValue>()) as i32;
        (*l).errfunc = offset;
        (*ci).status &= !(CallInfo::OAH | RECOVERY);
        if (*l).allowhook != 0 {
            (*ci).status |= CallInfo::OAH
        }
        (*ci).status |= CallInfo::YPCALL;
        if let Err(rc) = ldo::call_yieldable(l, n as usize, wanted) {
            return -rc;
        }
        (*ci).status &= !CallInfo::YPCALL;
        (*l).errfunc = (*ci).state.host.old_errfunc;
        adjust(l, wanted);
        LUA_OK
    }
}

unsafe fn finish_pcall(l: *mut lua_State, ci: *mut CallInfo) -> VmResult<i32> {
    unsafe {
        let recover = ((*ci).status & RECOVERY) >> 12;
        if recover != 0 {
            let at = usize::try_from((*ci).transfer.funcidx).map_err(|_| LUA_ERRRUN)?
                / size_of::<StackValue>();
            if at == 0 || at > (*l).top_index() {
                return Err(LUA_ERRRUN);
            }
            (*l).allowhook = u8::from((*ci).status & CallInfo::OAH != 0);
            let level = (*l).stack.ptr.add(at);
            lfunc::close_with(l, level, false, recover as i32, true)?;
            ldo::set_error(l, recover as i32, at);
            ldo::shrink_stack(l);
        }
        (*ci).status &= !(CallInfo::YPCALL | RECOVERY);
        (*l).errfunc = (*ci).state.host.old_errfunc;
        Ok(if recover == 0 {
            LUA_YIELD
        } else {
            recover as i32
        })
    }
}

unsafe fn unroll(l: *mut lua_State) -> VmResult<()> {
    unsafe {
        while (*l).ci != (&raw mut (*l).base_ci) {
            let ci = (*l).ci;
            if (*ci).is_lua() {
                runtime::luaV_finishOp(l)?;
                runtime::luaV_execute(l, None)?;
            } else {
                let n = if (*ci).status & CallInfo::CLSRET != 0 {
                    usize::try_from((*ci).transfer.nres).map_err(|_| LUA_ERRRUN)?
                } else {
                    let status = if (*ci).status & CallInfo::YPCALL != 0 {
                        finish_pcall(l, ci)?
                    } else {
                        LUA_YIELD
                    };
                    adjust(l, LUA_MULTRET);
                    continuation(l, ci, status)?
                };
                finish(l, ci, n)?;
            }
        }
        Ok(())
    }
}

unsafe fn resume_body(l: *mut lua_State, n: usize) -> VmResult<()> {
    unsafe {
        if (*l).status == 0 {
            return ldo::checked_entry(l, n, LUA_MULTRET);
        }
        let ci = (*l).ci;
        (*l).status = 0;
        if (*ci).is_lua() {
            if (*ci).status & CallInfo::HOOKYIELD == 0 {
                return Err(LUA_ERRRUN);
            }
            // Only traceexec sets HOOKYIELD and does so after saving pc+1.
            (*ci).state.lua.savedpc = (*ci).state.lua.savedpc.replay_hook();
            (*l).top.ptr = (*l).top.ptr.sub(n);
            runtime::luaV_execute(l, None)?;
        } else {
            #[cfg(feature = "rust-api")]
            if let Some(next) = (*l).native.next.take() {
                // Resume arguments replace the original native call's
                // arguments. Copy payloads only, never the close links.
                let args = (*l).top.ptr.sub(n);
                let dst = (*ci).func.ptr.add(1);
                if args < dst || !ldo::can_replace(l, dst) {
                    return Err(LUA_ERRRUN);
                }
                for i in 0..n {
                    StackValue::move_value(dst.add(i), args.add(i))
                }
                (*l).top.ptr = dst.add(n);
                let results = active::scope(l, &[], || crate::rust_api::resume_callback(l, next))?;
                finish(l, ci, results)?;
                return unroll(l);
            }
            let n = if (*ci).state.host.k.is_some() {
                continuation(l, ci, LUA_YIELD)?
            } else {
                n
            };
            finish(l, ci, n)?;
        }
        unroll(l)
    }
}

unsafe fn recover(l: *mut lua_State, mut result: VmResult<()>) -> VmResult<()> {
    unsafe {
        while let Err(rc) = result {
            if !(LUA_ERRRUN..=LUA_ERRERR).contains(&rc) {
                break;
            }
            let mut ci = (*l).ci;
            while !ci.is_null() && (*ci).status & CallInfo::YPCALL == 0 {
                ci = (*ci).previous
            }
            if ci.is_null() {
                return Err(ldo::normalize_error(l, rc));
            }
            let rc = protected(l, || ldo::handle_error(l, rc));
            if rc >= FORWARD {
                return Err(rc);
            }
            (*l).ci = ci;
            (*ci).status = ((*ci).status & !RECOVERY) | ((rc as u32) << 12);
            result = protected(l, || unroll(l));
        }
        result
    }
}

unsafe fn reject(l: *mut lua_State, n: usize, msg: &[u8]) -> i32 {
    unsafe {
        (*l).top.ptr = (*l).top.ptr.sub(n);
        if let Some(v) = (*l).api_string(msg) {
            (*l).push(v);
            LUA_ERRRUN
        } else {
            super::lapi::oom(&mut *l)
        }
    }
}

pub(crate) unsafe fn resume_thread(
    l: *mut lua_State,
    from: *mut lua_State,
    n: i32,
    out: *mut i32,
) -> i32 {
    unsafe {
        if n < 0 || out.is_null() || (!from.is_null() && (*from).global != (*l).global) {
            return LUA_ERRRUN;
        }
        let n = n as usize;
        let available = (*l).top_index().saturating_sub((*l).base_index());
        if n > available {
            return LUA_ERRRUN;
        }
        if (*l).status == 0 && (*l).ci != (&raw mut (*l).base_ci) {
            return reject(l, n, b"cannot resume non-suspended coroutine");
        }
        if ((*l).status == 0 && available == n) || (*l).status > LUA_YIELD as u8 {
            return reject(l, n, b"cannot resume dead coroutine");
        }
        let depth = if from.is_null() {
            0
        } else {
            (*from).ncalls & 0xffff
        };
        if depth >= 200 {
            return reject(l, n, b"C stack overflow");
        }
        (*l).ncalls = depth + 1;
        let result = boundary(l, from, || {
            let r = resume_body(l, n);
            recover(l, r)
        });
        let status = match result {
            Ok(()) => LUA_OK,
            Err(FORWARD) => return FORWARD,
            Err(code) if code >= CLOSED => code - CLOSED,
            Err(code) => code,
        };
        if status > LUA_YIELD {
            (*l).status = status as u8;
            ldo::set_error(l, status, (*l).top_index());
            (*(*l).ci).top.ptr = (*l).top.ptr;
        }
        *out = if status == LUA_YIELD {
            (*(*l).ci).transfer.nyield
        } else {
            ((*l).top_index() - (*l).base_index()) as i32
        };
        status
    }
}

#[cfg(feature = "rust-api")]
pub(crate) unsafe fn resume_native(
    l: *mut lua_State,
    from: *mut lua_State,
    n: i32,
    out: *mut i32,
) -> i32 {
    unsafe {
        let old = (*l).native.receiver;
        (*l).native.receiver = true;
        let status = resume_thread(l, from, n, out);
        (*l).native.receiver = old;
        status
    }
}

const CLOSED: i32 = 0x200;
pub(super) unsafe fn reset(l: *mut lua_State, status: i32) -> i32 {
    unsafe {
        let base = (*l).stack.ptr;
        let ci = &raw mut (*l).base_ci;
        (*l).ci = ci;
        (*ci).func.ptr = base;
        (*base).set_nil();
        (*ci).top.ptr = base.add(1 + LUA_MINSTACK);
        (*ci).state = FrameState {
            host: HostFrame {
                k: None,
                old_errfunc: 0,
                ctx: 0,
            },
        };
        (*ci).status = CallInfo::C;
        (*l).status = 0;
        // Preserve hook permission across reset, as in luaE_resetthread.
        (*l).errfunc = 0;
        #[cfg(feature = "rust-api")]
        if let Some(next) = (*l).native.next.take() {
            crate::rust_api::drop_at_boundary(next)
        }
        let status = if status == LUA_YIELD { LUA_OK } else { status };
        let rc = protected(l, || ldo::close_protected(l, 1, status));
        if rc >= FORWARD {
            return rc;
        }
        if rc == LUA_OK {
            (*l).top.ptr = (*l).stack.ptr.add(1)
        } else {
            ldo::set_error(l, rc, 1)
        }
        let g = (*l).global;
        let _ = ldo::luaD_reallocstack(l, (*g).alloc, &(*g).gcstopem, 1 + LUA_MINSTACK);
        rc
    }
}
pub(crate) unsafe fn close_thread(l: *mut lua_State, from: *mut lua_State) -> i32 {
    unsafe {
        if !from.is_null() && (*from).global != (*l).global {
            return LUA_ERRRUN;
        }
        (*l).ncalls = if from.is_null() {
            0
        } else {
            (*from).ncalls & 0xffff
        };
        let rc = reset(l, (*l).status.into());
        // A __close method can close its own coroutine. The nested reset
        // has already unwound the thread. Consume the private transfer
        // only upon returning to the distinct caller of lua_closethread.
        if l != from && rc >= CLOSED {
            rc - CLOSED
        } else {
            rc
        }
    }
}
#[cfg_attr(feature = "c-api", unsafe(export_name = "rs_closethread"))]
pub(crate) unsafe extern "C" fn rs_closethread_impl(
    l: *mut lua_State,
    from: *mut lua_State,
) -> i32 {
    unsafe {
        #[cfg(feature = "rust-api")]
        if (*l).native.depth != 0 {
            // An active Rust callback still owns stack guards and may
            // resume using them after a nested protected call returns.
            if !from.is_null() && (*from).global == (*l).global {
                return -ldebug::run_error(from, b"cannot close a thread inside a Rust callback");
            }
            return LUA_ERRRUN;
        }
        let rc = close_thread(l, from);
        if rc >= FORWARD {
            -rc
        } else if l == from {
            -(CLOSED + rc)
        } else {
            rc
        }
    }
}

#[cfg(feature = "c-api")]
mod abi;
