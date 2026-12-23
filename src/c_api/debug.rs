use crate::core::lhooks::{Hook, lua_Debug};
use crate::core::{lhooks, lstate::lua_State};
use std::ffi::{c_char, c_int};

#[unsafe(no_mangle)]
unsafe extern "C" fn lua_sethook(l: *mut lua_State, f: Option<Hook>, mask: c_int, count: c_int) {
    let l = crate::core::active::resolve(l);
    unsafe { lhooks::install_hook(&mut (*l).hooks, f, mask, count) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn lua_gethook(l: *mut lua_State) -> Option<Hook> {
    let l = crate::core::active::resolve(l);
    unsafe { lhooks::current_hook(&(*l).hooks) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn lua_gethookcount(l: *mut lua_State) -> c_int {
    let l = crate::core::active::resolve(l);
    unsafe { lhooks::hook_period(&(*l).hooks) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn lua_gethookmask(l: *mut lua_State) -> c_int {
    let l = crate::core::active::resolve(l);
    unsafe { lhooks::hook_mask(&(*l).hooks) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn lua_getstack(l: *mut lua_State, level: c_int, ar: *mut lua_Debug) -> c_int {
    let l = crate::core::active::resolve(l);
    unsafe { lhooks::stack_level(&*l, level, ar) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn lua_getlocal(
    l: *mut lua_State,
    ar: *const lua_Debug,
    n: c_int,
) -> *const c_char {
    let l = crate::core::active::resolve(l);
    unsafe { lhooks::get_local(&mut *l, ar, n) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn lua_setlocal(
    l: *mut lua_State,
    ar: *const lua_Debug,
    n: c_int,
) -> *const c_char {
    let l = crate::core::active::resolve(l);
    unsafe { lhooks::set_local(&mut *l, ar, n) }
}
