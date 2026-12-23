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
    defs::lobject::{StackValue, TValue},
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
    prior: *mut Boundary,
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
        let mut entry = Boundary { prior, from };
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
        let n = bridge::invoke_c(l, f)?;
        finish(l, ci, n)
    }
}

#[cfg(feature = "c-api")]
unsafe extern "C" {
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

pub(crate) unsafe fn rs_yieldk_impl(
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

pub(crate) unsafe fn rs_call_impl(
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

pub(crate) unsafe fn rs_pcallk_impl(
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
            if status == FORWARD {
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
