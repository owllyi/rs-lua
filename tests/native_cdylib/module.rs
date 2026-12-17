// Lua 5.5.1, default Linux configuration (lua_Integer = long long).
use std::ffi::{c_int, c_longlong, c_void};

type State = *mut c_void;

unsafe extern "C" {
    fn lua_pushcclosure(l: State, f: unsafe extern "C" fn(State) -> c_int, n: c_int);
    fn lua_tointegerx(l: State, index: c_int, ok: *mut c_int) -> c_longlong;
    fn lua_pushinteger(l: State, n: c_longlong);
    fn lua_pushboolean(l: State, b: c_int);
    fn checked_limit(l: State) -> c_int;
}

// SAFETY: require passes the live Lua state with spare stack space.
// A zero-upvalue C function is a light function and cannot raise a memory
// error. The checked C wrapper will run only after this entry has returned.
#[unsafe(no_mangle)]
unsafe extern "C" fn luaopen_limitrust(l: State) -> c_int {
    unsafe { lua_pushcclosure(l, checked_limit, 0) };
    1
}

// SAFETY: the C wrapper has checked all arguments. No allocation, unwinding,
// metamethod or error-raising API is needed while the Rust frame is live.
#[unsafe(no_mangle)]
unsafe extern "C" fn rust_limit(l: State) -> c_int {
    unsafe {
        let x = lua_tointegerx(l, 1, std::ptr::null_mut());
        let lo = lua_tointegerx(l, 2, std::ptr::null_mut());
        let hi = lua_tointegerx(l, 3, std::ptr::null_mut());
        let y = x.max(lo).min(hi);
        lua_pushinteger(l, y);
        lua_pushboolean(l, (x != y).into());
    }
    2
}
