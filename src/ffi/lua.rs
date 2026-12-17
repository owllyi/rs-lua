use std::ffi::{c_int, c_void};
pub(crate) type lua_Integer = i64;
pub(crate) type lua_Number = f64;
pub(crate) type lua_Alloc =
    unsafe extern "C" fn(*mut c_void, *mut c_void, usize, usize) -> *mut c_void;
#[cfg(any(feature = "c-api", not(feature = "rust-api")))]
pub(crate) const LUA_VERSION_NUM: c_int = 505;
pub(crate) const LUA_ERRRUN: c_int = 2;
pub(crate) const LUA_TNONE: c_int = -1;
pub(crate) const LUA_TNIL: u8 = 0;
pub(crate) const LUA_TNUMBER: u8 = 3;
pub(crate) const LUA_TTHREAD: u8 = 8;
pub(crate) const LUA_MINSTACK: usize = 20;
pub(crate) const LUA_REGISTRYINDEX: c_int = -(c_int::MAX / 2 + 1000);
use crate::core::lstate::lua_State;
pub(crate) type lua_CFunction = unsafe extern "C" fn(*mut lua_State) -> c_int;
pub(crate) type lua_WarnFunction =
    unsafe extern "C" fn(*mut c_void, *const std::ffi::c_char, c_int);
pub(crate) const LUA_TLIGHTUSERDATA: u8 = 2;
pub(crate) const LUA_TFUNCTION: u8 = 6;
pub(crate) const LUA_VLCF: u8 = LUA_TFUNCTION | (1 << 4);
#[cfg(any(feature = "c-api", feature = "rust-api"))]
pub(crate) mod status {
    use super::*;
    pub(crate) type lua_KFunction = unsafe extern "C" fn(*mut lua_State, c_int, isize) -> c_int;
    pub(crate) const LUA_YIELD: c_int = 1;
    pub(crate) const LUA_OK: c_int = 0;
    pub(crate) const LUA_MULTRET: c_int = -1;
    pub(crate) const LUA_ERRMEM: c_int = 4;
    pub(crate) const LUA_ERRERR: c_int = 5;
}
#[cfg(any(feature = "c-api", feature = "rust-api"))]
pub(crate) use status::*;
pub(crate) const LUA_TSTRING: u8 = 4;
pub(crate) const LUA_VSHRSTR: u8 = LUA_TSTRING;
pub(crate) const LUA_VLNGSTR: u8 = LUA_TSTRING | 16;
pub(crate) const LUA_VCCL: u8 = LUA_TFUNCTION | (2 << 4);
pub(crate) const LUA_TTABLE: u8 = 5;
pub(crate) const LUA_VLCL: u8 = LUA_TFUNCTION;
pub(crate) const LUA_TUPVAL: u8 = 9;
pub(crate) const LUA_TPROTO: u8 = 10;
pub(crate) const LUA_TBOOLEAN: u8 = 1;
pub(crate) const LUA_VTRUE: u8 = LUA_TBOOLEAN | 16;
pub(crate) const LUA_VNUMFLT: u8 = LUA_TNUMBER | 16;
pub(crate) const LUA_TUSERDATA: u8 = 7;
