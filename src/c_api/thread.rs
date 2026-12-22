use crate::core::{
    lresume::{resume_thread, yieldable},
    lstate::lua_State,
};
use std::ffi::c_int;

#[unsafe(no_mangle)]
unsafe extern "C" fn lua_isyieldable(l: *mut lua_State) -> c_int {
    let l = crate::core::active::resolve(l);
    yieldable(unsafe { &*l }) as c_int
}

// The public lua_resume in src/c_api/shim/protect.c owns the C transfer boundary.
#[unsafe(no_mangle)]
unsafe extern "C" fn rs_resume(
    l: *mut lua_State,
    from: *mut lua_State,
    n: c_int,
    results: *mut c_int,
) -> c_int {
    let l = crate::core::active::resolve(l);
    let from = crate::core::active::resolve(from);
    unsafe { resume_thread(l, from, n, results) }
}
