use crate::core::lstate::lua_State;
#[cfg(any(feature = "c-api", not(feature = "rust-api")))]
use crate::core::lstate::new_state;
use crate::core::string_view;
use std::{
    ffi::{CStr, c_char, c_int, c_void},
    io::Write,
    ptr::null_mut,
};

#[cfg(any(feature = "c-api", not(feature = "rust-api")))]
#[unsafe(no_mangle)]
unsafe extern "C" fn luaL_alloc(_: *mut c_void, p: *mut c_void, _: usize, n: usize) -> *mut c_void {
    unsafe { system_alloc(p, n) }
}

pub(crate) unsafe fn system_alloc(p: *mut c_void, n: usize) -> *mut c_void {
    unsafe extern "C" {
        fn malloc(n: usize) -> *mut c_void;
        fn realloc(p: *mut c_void, n: usize) -> *mut c_void;
        fn free(p: *mut c_void);
    }
    unsafe {
        if n == 0 {
            free(p);
            return null_mut();
        }
        if p.is_null() {
            malloc(n)
        } else {
            realloc(p, n)
        }
    }
}

#[cfg_attr(any(feature = "c-api", not(feature = "rust-api")), unsafe(no_mangle))]
pub(crate) extern "C" fn luaL_makeseed(_: *mut lua_State) -> u32 {
    use std::hash::{BuildHasher, Hasher};
    std::collections::hash_map::RandomState::new()
        .build_hasher()
        .finish() as u32
}

// The default handler keeps its state in the registered callback. Only
// single-piece warnings outside a continuation can be control messages.
unsafe fn control(ud: *mut c_void, msg: &[u8], more: c_int) -> bool {
    if more != 0 || !msg.starts_with(b"@") {
        return false;
    }
    match msg {
        b"@off" => unsafe { (*ud.cast::<lua_State>()).set_warning(Some(warn_off), ud) },
        b"@on" => unsafe { (*ud.cast::<lua_State>()).set_warning(Some(warn_on), ud) },
        _ => {}
    }
    true
}

unsafe extern "C" fn warn_off(ud: *mut c_void, msg: *const c_char, more: c_int) {
    unsafe { control(ud, CStr::from_ptr(msg).to_bytes(), more) };
}

unsafe fn write_warning(ud: *mut c_void, msg: &[u8], more: c_int, first: bool) {
    let mut stderr = std::io::stderr().lock();
    if first {
        let _ = stderr.write_all(b"Lua warning: ");
    }
    let _ = stderr.write_all(msg);
    if more != 0 {
        unsafe { (*ud.cast::<lua_State>()).set_warning(Some(warn_cont), ud) };
    } else {
        let _ = stderr.write_all(b"\n");
        unsafe { (*ud.cast::<lua_State>()).set_warning(Some(warn_on), ud) };
    }
}

unsafe extern "C" fn warn_cont(ud: *mut c_void, msg: *const c_char, more: c_int) {
    unsafe { write_warning(ud, CStr::from_ptr(msg).to_bytes(), more, false) };
}

unsafe extern "C" fn warn_on(ud: *mut c_void, msg: *const c_char, more: c_int) {
    let bytes = unsafe { CStr::from_ptr(msg) }.to_bytes();
    if !unsafe { control(ud, bytes, more) } {
        unsafe { write_warning(ud, bytes, more, true) };
    }
}

unsafe extern "C" fn panic_message(l: *mut lua_State) -> c_int {
    let s = unsafe { &*l };
    let msg = s
        .stack_value(-1)
        .and_then(|v| v.string())
        .map_or(&b"error object is not a string"[..], |p| unsafe {
            CStr::from_ptr(string_view(p).as_ptr().cast()).to_bytes()
        });
    let mut out = std::io::stderr().lock();
    let _ = out.write_all(b"PANIC: unprotected error in call to Lua API (");
    let _ = out.write_all(msg);
    let _ = out.write_all(b")\n");
    0
}

#[cfg(any(feature = "c-api", not(feature = "rust-api")))]
#[unsafe(no_mangle)]
unsafe extern "C" fn luaL_newstate() -> *mut lua_State {
    let l = unsafe { new_state(Some(luaL_alloc), null_mut(), luaL_makeseed(null_mut())) };
    unsafe { install_handlers(l) };
    l
}

pub(crate) unsafe fn install_handlers(l: *mut lua_State) {
    if !l.is_null() {
        unsafe {
            let s = &mut *l;
            s.heap.panicf = Some(panic_message);
            (*l).set_warning(Some(warn_on), l.cast());
        }
    }
}

#[cfg(any(feature = "c-api", not(feature = "rust-api")))]
#[unsafe(no_mangle)]
unsafe extern "C" fn luaL_loadbufferx(
    l: *mut lua_State,
    data: *const c_char,
    len: usize,
    name: *const c_char,
    mode: *const c_char,
) -> c_int {
    let l = crate::core::active::resolve(l);
    unsafe { luaL_loadbufferx_impl(l, data, len, name, mode) }
}

#[cfg(any(feature = "c-api", not(feature = "rust-api")))]
unsafe fn luaL_loadbufferx_impl(
    l: *mut lua_State,
    data: *const c_char,
    len: usize,
    name: *const c_char,
    mode: *const c_char,
) -> c_int {
    // Both copied and fixed buffers enter lua_load before reading bytes.
    unsafe { (*l).luaC_checkGC() };
    let bytes = if len == 0 {
        &[]
    } else {
        unsafe { std::slice::from_raw_parts(data.cast(), len) }
    };
    if unsafe { crate::core::lapi::fixed_mode(bytes, mode) } {
        let input = crate::core::lundump::FixedChunk::new(bytes);
        unsafe { (*l).load_fixed(input, name) }
    } else {
        unsafe { (*l).parse_buffer(bytes, name, mode) }
    }
}

#[cfg(any(feature = "c-api", not(feature = "rust-api")))]
#[unsafe(no_mangle)]
unsafe extern "C" fn luaL_loadstring(l: *mut lua_State, data: *const c_char) -> c_int {
    let l = crate::core::active::resolve(l);
    let len = unsafe { CStr::from_ptr(data).to_bytes().len() };
    unsafe { luaL_loadbufferx_impl(l, data, len, data, std::ptr::null()) }
}

#[cfg(all(feature = "rust-api", not(feature = "c-api")))]
pub(crate) unsafe fn emit_warning(l: *mut lua_State, msg: *const c_char, more: c_int) {
    // Only the Rust warning handlers installed by this module are available.
    let heap = unsafe { &(*l).heap };
    if let Some(f) = heap.warnf {
        unsafe { f(heap.ud_warn, msg, more) }
    }
}
