use crate::core::lstate::lua_State;
use crate::core::lstate::{close_state, new_state};
use crate::ffi::lua::*;
use std::ffi::c_uint;
use std::ffi::c_void;

#[unsafe(no_mangle)]
extern "C" fn lua_version(_: *mut lua_State) -> lua_Number {
    LUA_VERSION_NUM.into()
}

#[unsafe(no_mangle)]
unsafe extern "C" fn lua_getallocf(l: *mut lua_State, ud: *mut *mut c_void) -> lua_Alloc {
    let l = crate::core::active::resolve(l);
    let alloc = unsafe { (&*l).alloc };
    if !ud.is_null() {
        unsafe { ud.write(alloc.ud) }
    }
    alloc.f
}

#[unsafe(no_mangle)]
unsafe extern "C" fn lua_setallocf(l: *mut lua_State, f: lua_Alloc, ud: *mut c_void) {
    let l = crate::core::active::resolve(l);
    unsafe {
        (&*l).alloc.install(f, ud);
    }
}

const IDENT:&[u8]=b"$LuaVersion: Lua 5.5.1  Copyright (C) 1994-2026 Lua.org, PUC-Rio $$LuaAuthors: R. Ierusalimschy, L. H. de Figueiredo, W. Celes $\0";
#[unsafe(no_mangle)]
pub static lua_ident: [u8; IDENT.len()] = *IDENT.first_chunk().unwrap();

#[unsafe(no_mangle)]
unsafe extern "C" fn lua_atpanic(
    l: *mut lua_State,
    panicf: Option<lua_CFunction>,
) -> Option<lua_CFunction> {
    let l = crate::core::active::resolve(l);
    let s = unsafe { &mut *l };
    std::mem::replace(&mut s.heap.panicf, panicf)
}

#[unsafe(no_mangle)]
unsafe extern "C" fn lua_setwarnf(l: *mut lua_State, f: Option<lua_WarnFunction>, ud: *mut c_void) {
    let l = crate::core::active::resolve(l);
    unsafe { (*l).set_warning(f, ud) };
}

// Snapshot the pair for a single piece. The callback may replace itself.
#[unsafe(no_mangle)]
unsafe extern "C" fn rs_getwarnf(
    l: *mut lua_State,
    ud: *mut *mut c_void,
) -> Option<lua_WarnFunction> {
    let l = crate::core::active::resolve(l);
    let s = unsafe { &*l };
    unsafe { ud.write(s.heap.ud_warn) };
    s.heap.warnf
}

#[unsafe(no_mangle)]
unsafe extern "C" fn lua_newstate(
    f: Option<lua_Alloc>,
    ud: *mut c_void,
    seed: c_uint,
) -> *mut lua_State {
    unsafe { new_state(f, ud, seed) }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn lua_close(l: *mut lua_State) {
    let l = crate::core::active::resolve(l);
    unsafe { close_state(l) }
}
