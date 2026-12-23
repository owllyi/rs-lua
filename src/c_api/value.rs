//! Translate Lua stack indices and optional C outputs at the ABI boundary.
//! Numeric coercion and identity rules stay with the shared value type.
use crate::core::lstate::lua_State;
use crate::defs::lobject::{TValue, Value};
use crate::ffi::lua::*;
use std::ffi::{c_char, c_int, c_void};

#[unsafe(no_mangle)]
unsafe extern "C" fn lua_type(l: *mut lua_State, idx: c_int) -> c_int {
    let l = crate::core::active::resolve(l);
    let s = unsafe { &*l };
    s.value(idx).map_or(LUA_TNONE, |v| (v.tt & 15).into())
}

#[unsafe(no_mangle)]
unsafe extern "C" fn lua_isinteger(l: *mut lua_State, idx: c_int) -> c_int {
    let l = crate::core::active::resolve(l);
    let s = unsafe { &*l };
    if let Some(v) = s.stack_value(idx) {
        return (v.tt == LUA_TNUMBER) as c_int;
    }
    (idx <= LUA_REGISTRYINDEX && pseudo_integer(s, idx)) as c_int
}

#[inline(never)]
fn pseudo_integer(s: &lua_State, idx: c_int) -> bool {
    s.value(idx).is_some_and(|v| v.tt == LUA_TNUMBER)
}

#[unsafe(no_mangle)]
unsafe extern "C" fn lua_tointegerx(l: *mut lua_State, idx: c_int, ok: *mut c_int) -> lua_Integer {
    let l = crate::core::active::resolve(l);
    // SAFETY: the C caller supplies a live state. Finish all state reads
    // before writing the optional output, which may be uninitialized.
    let s = unsafe { &*l };
    let finish = |value: Option<lua_Integer>| {
        if !ok.is_null() {
            // SAFETY: a non-null isnum points to one writable C int.
            unsafe { ok.write(value.is_some() as c_int) }
        }
        value.unwrap_or(0)
    };
    if let Some(i) = s.stack_value(idx).and_then(TValue::as_integer) {
        return finish(Some(i));
    }
    convert_integer(s, idx, finish)
}

// Keep the fallback tail-callable. The C entry owns the output policy.
#[inline(never)]
fn convert_integer(
    s: &lua_State,
    idx: c_int,
    finish: impl FnOnce(Option<lua_Integer>) -> lua_Integer,
) -> lua_Integer {
    finish(s.value(idx).and_then(TValue::to_integer))
}

#[unsafe(no_mangle)]
unsafe extern "C" fn lua_pushinteger(l: *mut lua_State, i: lua_Integer) {
    let l = crate::core::active::resolve(l);
    unsafe { (*l).push(TValue::integer(i)) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn lua_tocfunction(l: *mut lua_State, idx: c_int) -> Option<lua_CFunction> {
    let l = crate::core::active::resolve(l);
    unsafe { lua_tocfunction_impl(l, idx) }
}

unsafe fn lua_tocfunction_impl(l: *mut lua_State, idx: c_int) -> Option<lua_CFunction> {
    let s = unsafe { &*l };
    s.value(idx).and_then(TValue::as_c_function)
}
#[unsafe(no_mangle)]
unsafe extern "C" fn lua_iscfunction(l: *mut lua_State, idx: c_int) -> c_int {
    let l = crate::core::active::resolve(l);
    unsafe { lua_tocfunction_impl(l, idx).is_some() as c_int }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn lua_pushlightuserdata(l: *mut lua_State, p: *mut c_void) {
    let l = crate::core::active::resolve(l);
    unsafe {
        (*l).push(TValue {
            tt: LUA_TLIGHTUSERDATA,
            value: Value { p },
        })
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn lua_touserdata(l: *mut lua_State, idx: c_int) -> *mut c_void {
    let l = crate::core::active::resolve(l);
    let s = unsafe { &*l };
    s.value(idx)
        .and_then(TValue::user_pointer)
        .unwrap_or(std::ptr::null_mut())
}

#[unsafe(no_mangle)]
unsafe extern "C" fn lua_pushnil(l: *mut lua_State) {
    let l = crate::core::active::resolve(l);
    unsafe { (*l).push(TValue::NIL) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn lua_pushvalue(l: *mut lua_State, idx: c_int) {
    let l = crate::core::active::resolve(l);
    let s = unsafe { &mut *l };
    s.push(s.value(idx).unwrap_or(TValue::NIL))
}

#[unsafe(no_mangle)]
unsafe extern "C" fn lua_tothread(l: *mut lua_State, idx: c_int) -> *mut lua_State {
    let l = crate::core::active::resolve(l);
    let s = unsafe { &*l };
    s.value(idx)
        .and_then(TValue::as_thread)
        .unwrap_or(std::ptr::null_mut())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn lua_pushthread(l: *mut lua_State) -> c_int {
    let l = crate::core::active::resolve(l);
    let s = unsafe { &mut *l };
    s.push(s.identity());
    (s.main == l) as c_int
}
#[unsafe(no_mangle)]
unsafe extern "C" fn lua_status(l: *mut lua_State) -> c_int {
    let l = crate::core::active::resolve(l);
    unsafe { (*l).status }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn lua_rawequal(l: *mut lua_State, x: c_int, y: c_int) -> c_int {
    let l = crate::core::active::resolve(l);
    let s = unsafe { &*l };
    s.value(x)
        .zip(s.value(y))
        .is_some_and(|(a, b)| a.raw_equal(b)) as c_int
}

#[unsafe(no_mangle)]
unsafe extern "C" fn lua_pushnumber(l: *mut lua_State, n: lua_Number) {
    let l = crate::core::active::resolve(l);
    unsafe { (*l).push(TValue::float(n)) }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn lua_pushboolean(l: *mut lua_State, b: c_int) {
    let l = crate::core::active::resolve(l);
    unsafe { (*l).push(TValue::boolean(b != 0)) }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn lua_toboolean(l: *mut lua_State, idx: c_int) -> c_int {
    let l = crate::core::active::resolve(l);
    unsafe { (*l).value(idx).is_some_and(TValue::truth) as c_int }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn lua_isnumber(l: *mut lua_State, idx: c_int) -> c_int {
    let l = crate::core::active::resolve(l);
    unsafe { (*l).value(idx).and_then(TValue::numeric).is_some() as c_int }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn lua_isstring(l: *mut lua_State, idx: c_int) -> c_int {
    let l = crate::core::active::resolve(l);
    unsafe {
        (*l).value(idx)
            .is_some_and(|v| matches!(v.tt & 15, LUA_TSTRING | LUA_TNUMBER)) as c_int
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn lua_tonumberx(l: *mut lua_State, idx: c_int, ok: *mut c_int) -> lua_Number {
    let l = crate::core::active::resolve(l);
    // Numeric stack values require no string conversion or pseudo-index lookup.
    let s = unsafe { &*l };
    let finish = |value: Option<lua_Number>| {
        if !ok.is_null() {
            // SAFETY: the optional C output is writable and need not be initialized.
            unsafe { ok.write(value.is_some() as c_int) }
        }
        value.unwrap_or(0.0)
    };
    if let Some(n) = s.stack_value(idx).and_then(TValue::number) {
        return finish(Some(n));
    }
    convert_number(s, idx, finish)
}

#[inline(never)]
fn convert_number(
    s: &lua_State,
    idx: c_int,
    finish: impl FnOnce(Option<lua_Number>) -> lua_Number,
) -> lua_Number {
    finish(
        s.value(idx)
            .and_then(TValue::numeric)
            .and_then(TValue::number),
    )
}

#[unsafe(no_mangle)]
unsafe extern "C" fn lua_rawlen(l: *mut lua_State, idx: c_int) -> u64 {
    let l = crate::core::active::resolve(l);
    let s = unsafe { &*l };
    if let Some(text) = s.stack_string(idx) {
        return text.len() as u64;
    }
    other_rawlen(s, idx)
}

#[inline(never)]
fn other_rawlen(s: &lua_State, idx: c_int) -> u64 {
    let Some((v, text)) = s.value_with_string(idx) else {
        return 0;
    };
    if let Some(t) = v.table() {
        return unsafe { (*t).luaH_getn(s.seed) as u64 };
    }
    if let Some(p) = v.userdata() {
        return unsafe { crate::core::luserdata::Udata::len(p) as u64 };
    }
    text.map_or(0, |t| t.len() as u64)
}
#[unsafe(no_mangle)]
unsafe extern "C" fn lua_stringtonumber(l: *mut lua_State, p: *const c_char) -> usize {
    let l = crate::core::active::resolve(l);
    let bytes = unsafe { std::ffi::CStr::from_ptr(p) }.to_bytes();
    if let Some(n) = crate::core::lobject::luaO_str2num(bytes) {
        unsafe { (*l).push(n) }
        bytes.len() + 1
    } else {
        0
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn lua_numbertocstring(l: *mut lua_State, idx: c_int, out: *mut c_char) -> u32 {
    let l = crate::core::active::resolve(l);
    let mut buf = [0u8; 64];
    let Some(n) = unsafe { (*l).value(idx) }.and_then(|v| v.luaO_tostringbuff(&mut buf)) else {
        return 0;
    };
    unsafe {
        out.cast::<u8>()
            .copy_from_nonoverlapping(buf.as_ptr(), n + 1)
    }
    (n + 1) as u32
}

#[unsafe(no_mangle)]
unsafe extern "C" fn lua_typename(_l: *mut lua_State, t: c_int) -> *const std::ffi::c_char {
    let _l = crate::core::active::resolve(_l);
    crate::core::lapi::type_name(t).as_ptr()
}
