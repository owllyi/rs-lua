use crate::core::lapi::replace_at;
use crate::core::lstate::lua_State;
use crate::defs::lobject::TValue;
use crate::ffi::lua::*;
use std::ffi::c_int;

#[unsafe(no_mangle)]
unsafe extern "C" fn lua_checkstack(l: *mut lua_State, n: c_int) -> c_int {
    let l = crate::core::active::resolve(l);
    (n >= 0 && unsafe { (*l).api_reserve(n as usize) }) as c_int
}

#[unsafe(no_mangle)]
unsafe extern "C" fn lua_gettop(l: *mut lua_State) -> c_int {
    let l = crate::core::active::resolve(l);
    unsafe { lua_gettop_impl(l) }
}

unsafe fn lua_gettop_impl(l: *mut lua_State) -> c_int {
    let s = unsafe { &*l };
    (s.top - s.base) as c_int
}

#[unsafe(no_mangle)]
unsafe extern "C" fn lua_absindex(l: *mut lua_State, idx: c_int) -> c_int {
    let l = crate::core::active::resolve(l);
    if idx > 0 || idx <= LUA_REGISTRYINDEX {
        idx
    } else {
        (unsafe { lua_gettop_impl(l) }) + 1 + idx
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn lua_xmove(from: *mut lua_State, to: *mut lua_State, n: c_int) {
    let from = crate::core::active::resolve(from);
    let to = crate::core::active::resolve(to);
    unsafe { crate::core::lstate::move_values(from, to, n) }
}

#[cfg(not(feature = "c-api"))]
#[unsafe(no_mangle)]
unsafe extern "C" fn lua_settop(l: *mut lua_State, idx: c_int) {
    let l = crate::core::active::resolve(l);
    let s = unsafe { &mut *l };
    if idx < 0 {
        let n = (-1 - idx) as usize;
        assert!(n <= s.top - s.base);
        s.top -= n;
    } else {
        s.set_top(s.base + idx as usize)
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn lua_copy(l: *mut lua_State, from: c_int, to: c_int) {
    let l = crate::core::active::resolve(l);
    let s = unsafe { &mut *l };
    let v = s.value(from).unwrap_or(TValue::NIL);
    replace_at(s, to, v);
}

fn reverse(s: &mut lua_State, mut lo: usize, mut hi: usize) {
    while lo + 1 < hi {
        hi -= 1;
        let t = s.slot(lo);
        s.put(lo, s.slot(hi));
        s.put(hi, t);
        lo += 1;
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn lua_rotate(l: *mut lua_State, idx: c_int, n: c_int) {
    let l = crate::core::active::resolve(l);
    let s = unsafe { &mut *l };
    let Some(lo) = s.index(idx) else { return };
    let mid = if n < 0 {
        lo + n.unsigned_abs() as usize
    } else {
        s.top - n as usize
    };
    reverse(s, lo, mid);
    reverse(s, mid, s.top);
    reverse(s, lo, s.top);
}
