// Lua 5.5.1 ldo.c hooks and ldebug.c tracing. C callbacks return
// through the existing protected C trampoline, never across Rust frames.
use super::{
    active, ldebug,
    ldo::{self, VmResult},
    lfunc::RuntimeProto,
    lstate::{CallInfo, lua_State},
};
use crate::{defs::lopcodes::*, ffi::lua::*};
use std::ffi::{c_char, c_int};

pub(crate) const MASKCALL: u8 = 1;
pub(crate) const MASKRET: u8 = 2;
pub(crate) const MASKLINE: u8 = 4;
pub(crate) const MASKCOUNT: u8 = 8;
#[cfg(feature = "c-api")]
pub(crate) type Hook = unsafe extern "C" fn(*mut lua_State, *mut lua_Debug);
#[cfg(not(feature = "c-api"))]
pub(crate) type Hook = unsafe extern "C" fn(*mut lua_State, *const lua_Debug) -> c_int;
#[cfg(feature = "c-api")]
unsafe extern "C" {
    #[expect(improper_ctypes, reason = "C sees lua_State only through opaque pointers, never by value")]
    fn rs_invoke_hook(l: *mut lua_State, hook: Hook, ar: *mut lua_Debug) -> c_int;
}

#[repr(C)]
pub(crate) struct lua_Debug {
    pub event: c_int,
    pub name: *const c_char,
    pub namewhat: *const c_char,
    pub what: *const c_char,
    pub source: *const c_char,
    pub srclen: usize,
    pub currentline: c_int,
    pub linedefined: c_int,
    pub lastlinedefined: c_int,
    pub nups: u8,
    pub nparams: u8,
    pub isvararg: c_char,
    pub extraargs: u8,
    pub istailcall: c_char,
    pub ftransfer: c_int,
    pub ntransfer: c_int,
    pub short_src: [u8; 60],
    i_ci: *mut CallInfo,
}
impl lua_Debug {
    pub(crate) fn blank() -> Self {
        // Integer, raw pointer and byte-array fields all permit zero.
        unsafe { std::mem::zeroed() }
    }
    pub(crate) fn at(s: &lua_State, level: i32) -> Option<Self> {
        let mut ar = Self::blank();
        if unsafe { stack_level(s, level, &mut ar) } == 0 {
            None
        } else {
            Some(ar)
        }
    }
}
pub(crate) unsafe fn stack_level(s: &lua_State, level: i32, ar: *mut lua_Debug) -> i32 {
    if level < 0 || ar.is_null() {
        return 0;
    }
    unsafe {
        let mut ci = s.ci;
        for _ in 0..level {
            if ci.is_null() {
                return 0;
            }
            ci = (*ci).previous;
        }
        if ci.is_null() || (*ci).previous.is_null() {
            return 0;
        }
        (*ar).i_ci = ci;
        1
    }
}

pub(crate) fn install_hook(s: &mut lua_State, f: Option<Hook>, mask: i32, count: i32) {
    s.hook = if mask == 0 { None } else { f };
    s.hookmask = if s.hook.is_none() { 0 } else { mask & 255 };
    s.basehookcount = count;
    s.hookcount = count;
    if s.hookmask == 0 {
        return;
    }
    unsafe {
        let mut ci = s.ci;
        while !ci.is_null() {
            if (*ci).is_lua() {
                (*ci).state.lua.trap = 1
            }
            ci = (*ci).previous;
        }
    }
}
pub(crate) fn current_hook(s: &lua_State) -> Option<Hook> {
    s.hook
}
pub(crate) fn hook_period(s: &lua_State) -> i32 {
    s.basehookcount
}
pub(crate) fn hook_mask(s: &lua_State) -> i32 {
    s.hookmask
}

unsafe fn proto(ci: *mut CallInfo) -> VmResult<*mut RuntimeProto> {
    unsafe {
        let cl = (*(*ci).func.ptr).get().lua_closure().ok_or(LUA_ERRRUN)?;
        Ok((*cl).prototype)
    }
}
pub(super) unsafe fn position(
    p: *mut RuntimeProto,
    pc: super::lvm::runtime::SavedPc,
) -> VmResult<usize> {
    unsafe {
        let pc = pc.address();
        let range = (*p).code.as_ptr_range();
        if pc < range.start || pc > range.end || !pc.is_aligned() {
            return Err(LUA_ERRRUN);
        }
        Ok((pc.addr() - range.start.addr()) / size_of::<Instruction>())
    }
}
pub(super) unsafe fn line_at(p: *mut RuntimeProto, pc: usize) -> i32 {
    unsafe {
        ldebug::luaG_getfuncline((*p).first as usize, &(*p).lines, &(*p).abs, pc)
            .map_or(-1, |n| n as i32)
    }
}

pub(super) unsafe fn event(
    l: *mut lua_State,
    event: i32,
    line: i32,
    first: i32,
    n: i32,
) -> VmResult<()> {
    unsafe {
        let Some(hook) = (*l).hook else { return Ok(()) };
        if (*l).allowhook == 0 {
            return Ok(());
        }
        let ci = (*l).ci;
        let top = (*l).top_index();
        let limit = (*ci).top.ptr.offset_from_unsigned((*l).stack.ptr);
        let mut ar = lua_Debug::blank();
        ar.event = event;
        ar.currentline = line;
        ar.i_ci = ci;
        (*l).ftransfer = first;
        (*l).ntransfer = n;
        if (*ci).is_lua() && (*l).top.ptr < (*ci).top.ptr {
            (*l).top.ptr = (*ci).top.ptr
        }
        ldo::reserve(l, (*l).top.ptr, LUA_MINSTACK)?;
        (*ci).top.ptr = (*ci).top.ptr.max((*l).top.ptr.add(LUA_MINSTACK));
        (*l).allowhook = 0;
        (*ci).status |= CallInfo::HOOKED;
        let status = active::scope(l, &[], || {
            #[cfg(feature = "c-api")]
            {
                rs_invoke_hook(l, hook, &mut ar)
            }
            #[cfg(not(feature = "c-api"))]
            {
                hook(l, &ar)
            }
        });
        // An error exits luaD_hook before its normal epilogue. Leave the
        // failing frame visible to getinfo and the protected error handler.
        if status != LUA_OK {
            return Err(status);
        }
        (*l).allowhook = 1;
        (*ci).status &= !CallInfo::HOOKED;
        (*ci).top.ptr = (*l).stack.ptr.add(limit);
        (*l).top.ptr = (*l).stack.ptr.add(top);
        Ok(())
    }
}

pub(super) unsafe fn call_event(l: *mut lua_State, ci: *mut CallInfo) -> VmResult<()> {
    unsafe {
        (*l).oldpc = 0;
        if (*l).hookmask & 1 == 0 {
            return Ok(());
        }
        let p = proto(ci)?;
        let pc = (*ci).state.lua.savedpc;
        if position(p, pc)? >= (&(*p).code).len() {
            return Err(LUA_ERRRUN);
        }
        (*ci).state.lua.savedpc = pc.after_hook();
        let kind = if (*ci).status & CallInfo::TAIL != 0 {
            4
        } else {
            0
        };
        let status = event(l, kind, -1, 1, (*p).params.into());
        if status.is_ok() {
            (*ci).state.lua.savedpc = pc;
        }
        status
    }
}

pub(super) unsafe fn return_event(l: *mut lua_State, ci: *mut CallInfo, n: usize) -> VmResult<()> {
    unsafe {
        if (*l).hookmask & 2 != 0 {
            let mut delta = 0;
            if (*ci).is_lua() {
                let p = proto(ci)?;
                if (*p).flags & 1 != 0 {
                    delta = usize::try_from((*ci).state.lua.nextraargs).map_err(|_| LUA_ERRRUN)?
                        + usize::from((*p).params)
                        + 1;
                }
            }
            let func = (*ci).func.ptr;
            if delta > (*l).stack_last.ptr.offset_from_unsigned(func) || n > (*l).top_index() {
                return Err(LUA_ERRRUN);
            }
            (*ci).func.ptr = func.add(delta);
            let first = (*l).top.ptr.sub(n).offset_from((*ci).func.ptr) as i32;
            event(l, 1, -1, first, n as i32)?;
            (*ci).func.ptr = (*ci).func.ptr.sub(delta);
        }
        let prev = (*ci).previous;
        if !prev.is_null() && (*prev).is_lua() {
            (*l).oldpc = position(proto(prev)?, (*prev).state.lua.savedpc)? as i32 - 1;
        }
        Ok(())
    }
}

pub(super) unsafe fn tracecall(l: *mut lua_State, ci: *mut CallInfo) -> VmResult<i32> {
    unsafe {
        let p = proto(ci)?;
        (*ci).state.lua.trap = 1;
        if (*ci).state.lua.savedpc.address() == (*p).code.as_ptr() {
            if (*p).flags & 3 != 0 {
                return Ok(0);
            }
            if (*ci).status & CallInfo::HOOKYIELD == 0 {
                call_event(l, ci)?
            }
        }
        Ok(1)
    }
}

pub(super) unsafe fn traceexec(
    l: *mut lua_State,
    ci: *mut CallInfo,
    pc: super::lvm::runtime::SavedPc,
) -> VmResult<i32> {
    unsafe {
        let mask = (*l).hookmask as u8;
        if mask & (MASKLINE | MASKCOUNT) == 0 {
            (*ci).state.lua.trap = 0;
            return Ok(0);
        }
        let p = proto(ci)?;
        let pos = position(p, pc)?;
        let i = *(&(*p).code).get(pos).ok_or(LUA_ERRRUN)?;
        (*ci).state.lua.savedpc = pc.after_hook();
        let mut count = false;
        if mask & MASKCOUNT != 0 {
            (*l).hookcount = (*l).hookcount.wrapping_sub(1);
            count = (*l).hookcount == 0;
        }
        if count {
            (*l).hookcount = (*l).basehookcount
        } else if mask & MASKLINE == 0 {
            return Ok(1);
        }
        if (*ci).status & CallInfo::HOOKYIELD != 0 {
            (*ci).status &= !CallInfo::HOOKYIELD;
            return Ok(1);
        }
        let consumes_top = match i.op() {
            OP_SETLIST => i.b() & 63 == 0,
            OP_VARARGPREP => true,
            OP_CALL | OP_TAILCALL | OP_RETURN => i.b() == 0,
            _ => false,
        };
        if !consumes_top {
            (*l).top.ptr = (*ci).top.ptr
        }
        if count {
            event(l, 3, -1, 0, 0)?
        }
        if mask & MASKLINE != 0 {
            let old = (*l).oldpc as usize;
            let old = if old < (&(*p).code).len() { old } else { 0 };
            let line = line_at(p, pos);
            if pos <= old || line_at(p, old) != line {
                event(l, 2, line, 0, 0)?
            }
            (*l).oldpc = pos as i32;
        }
        if (*l).status == LUA_YIELD as u8 {
            if count {
                (*l).hookcount = 1
            }
            (*ci).status |= CallInfo::HOOKYIELD;
            return Err(LUA_YIELD);
        }
        Ok(1)
    }
}

mod inspect;
#[cfg(any(feature = "rust-api", feature = "c-api", test))]
pub(crate) use inspect::{get_local, set_local};

#[cfg(feature = "stack-probe")]
#[unsafe(no_mangle)]
unsafe extern "C" fn rs_test_control_frame(l: *mut lua_State, out: *mut i64) -> i32 {
    unsafe {
        let ci = (*l).ci;
        if !(*ci).is_lua() || out.is_null() {
            return 0;
        }
        let Ok(p) = proto(ci) else { return 0 };
        let Ok(next) = position(p, (*ci).state.lua.savedpc) else {
            return 0;
        };
        let Some(at) = next.checked_sub(1) else {
            return 0;
        };
        let mut depth = 0i64;
        let mut frame = ci;
        while !frame.is_null() {
            depth += i64::from((*frame).is_lua());
            frame = (*frame).previous;
        }
        let base = (*l).base_index() as i64;
        let snapshot = [
            i64::from((*p).first),
            depth,
            at as i64,
            i64::from((&(*p).code)[at].op()),
            base,
            (*l).top_index() as i64,
            base + i64::from((*p).slots),
            i64::from((*ci).wanted()),
        ];
        out.copy_from_nonoverlapping(snapshot.as_ptr(), snapshot.len());
        1
    }
}
