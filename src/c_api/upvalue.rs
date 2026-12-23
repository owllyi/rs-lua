//! C callers supply a live state and the stack space required by lua.h.
use crate::core::{lstate::lua_State, upvalue};
use std::ffi::{c_char, c_int, c_void};

#[unsafe(no_mangle)]
unsafe extern "C" fn lua_upvalueid(l: *mut lua_State, idx: c_int, n: c_int) -> *mut c_void {
    let l = crate::core::active::resolve(l);
    upvalue::id(unsafe { &*l }, idx, n)
}
#[unsafe(no_mangle)]
unsafe extern "C" fn lua_getupvalue(l: *mut lua_State, idx: c_int, n: c_int) -> *const c_char {
    let l = crate::core::active::resolve(l);
    upvalue::get(unsafe { &mut *l }, idx, n)
}
#[unsafe(no_mangle)]
unsafe extern "C" fn lua_setupvalue(l: *mut lua_State, idx: c_int, n: c_int) -> *const c_char {
    let l = crate::core::active::resolve(l);
    upvalue::set(unsafe { &mut *l }, idx, n)
}
#[unsafe(no_mangle)]
unsafe extern "C" fn lua_upvaluejoin(l: *mut lua_State, a: c_int, i: c_int, b: c_int, j: c_int) {
    let l = crate::core::active::resolve(l);
    upvalue::join(unsafe { &mut *l }, a, i, b, j)
}
