use crate::core::{lstate::lua_State, luserdata};
use crate::ffi::lua::{LUA_TLIGHTUSERDATA, LUA_TUSERDATA};
use std::ffi::{c_int, c_void};

#[unsafe(no_mangle)]
unsafe extern "C" fn lua_getiuservalue(l: *mut lua_State, idx: c_int, n: c_int) -> c_int {
    let l = crate::core::active::resolve(l);
    unsafe { luserdata::get_user_value(&mut *l, idx, n) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn lua_setiuservalue(l: *mut lua_State, idx: c_int, n: c_int) -> c_int {
    let l = crate::core::active::resolve(l);
    unsafe { luserdata::set_user_value(&mut *l, idx, n) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn lua_topointer(l: *mut lua_State, idx: c_int) -> *const c_void {
    let l = crate::core::active::resolve(l);
    unsafe { luserdata::object_pointer(&*l, idx) }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn lua_isuserdata(l: *mut lua_State, idx: c_int) -> c_int {
    let l = crate::core::active::resolve(l);
    (unsafe { &*l }
        .value(idx)
        .is_some_and(|v| matches!(v.tt & 15, LUA_TLIGHTUSERDATA | LUA_TUSERDATA))) as c_int
}
