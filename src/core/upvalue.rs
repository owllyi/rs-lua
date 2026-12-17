//! Shared closure operations for the debug library and C adapter.
//! A missing upvalue leaves the stack unchanged. Names are borrowed
//! from the live prototype or a static string.
use super::{lfunc::LClosure, lstate::lua_State, string_view};
use crate::defs::lobject::TValue;
use std::ffi::{c_char, c_int, c_void};

fn lua_capture(f: TValue, n: c_int) -> Option<(TValue, *const c_char)> {
    let i = usize::try_from(n).ok()?.checked_sub(1)?;
    unsafe {
        let closure = f.lua_closure()?;
        let v = LClosure::captures(closure).get(i)?;
        let desc = &(&*(*closure).prototype).up[i];
        let name = desc
            .name
            .value()
            .string()
            .map_or(c"(no name)".as_ptr(), |p| string_view(p).as_ptr().cast());
        Some((v, name))
    }
}
pub(crate) fn id(s: &lua_State, idx: c_int, n: c_int) -> *mut c_void {
    let Some(f) = s.value(idx) else {
        return std::ptr::null_mut();
    };
    if let Some(p) = f.c_upvalue(n) {
        return p.cast();
    }
    lua_capture(f, n)
        .and_then(|(v, _)| v.upval())
        .map_or(std::ptr::null_mut(), |p| p.cast())
}
pub(crate) fn get(s: &mut lua_State, idx: c_int, n: c_int) -> *const c_char {
    let Some(f) = s.value(idx) else {
        return std::ptr::null();
    };
    if let Some(p) = f.c_upvalue(n) {
        s.push(unsafe { p.read() });
        return c"".as_ptr();
    }
    if let Some((v, name)) = lua_capture(f, n)
        && let Some(value) = s.read_upval(v)
    {
        s.push(value);
        return name;
    }
    std::ptr::null()
}
pub(crate) fn set(s: &mut lua_State, idx: c_int, n: c_int) -> *const c_char {
    let Some(f) = s.value(idx) else {
        return std::ptr::null();
    };
    let value = s.slot(s.top - 1);
    if let Some(p) = f.c_upvalue(n) {
        s.top -= 1;
        s.heap.barrier(value);
        unsafe {
            s.alloc.remember_write(f.gc_object().unwrap(), value);
            p.write(value)
        }
        return c"".as_ptr();
    }
    if let Some((v, name)) = lua_capture(f, n)
        && s.write_upval(v, value).is_some()
    {
        s.top -= 1;
        return name;
    }
    std::ptr::null()
}
pub(crate) fn join(s: &mut lua_State, a: c_int, i: c_int, b: c_int, j: c_int) {
    if let Some(f) = s.value(a).and_then(TValue::lua_closure)
        && let Some((v, _)) = s.value(b).and_then(|g| lua_capture(g, j))
        && i > 0
        && unsafe { LClosure::captures(f).set((i - 1) as usize, v).is_some() }
    {
        unsafe {
            s.alloc.remember_write(f.cast(), v);
        }
        s.heap.barrier(v);
    }
}
