// Lua 5.5.1 lapi.c. The debug library and C API share the same cell
// identity. No allocation or callout between lookup and access.
use super::{
    ldo,
    lfunc::{LClosure, UpVal},
    lgc,
    lstate::lua_State,
};
use crate::defs::lobject::{GCObject, TValue};
use std::{
    ffi::{c_char, c_void},
    ptr::{null, null_mut},
};

enum Capture {
    Lua(*mut UpVal),
    Host(*mut GCObject, *mut TValue),
}

fn lookup(s: &lua_State, idx: i32, n: i32) -> Option<(Capture, *const c_char)> {
    let i = usize::try_from(n).ok()?.checked_sub(1)?;
    let f = s.value(idx)?;
    // The closure is rooted by the stack, registry or current host frame.
    unsafe {
        if let Some(cl) = f.lua_closure() {
            let uv = LClosure::capture(cl, i)?;
            let p = &*(*cl).prototype;
            let name =
                p.up.get(i)?
                    .name
                    .value()
                    .string_view()
                    .map_or(c"(no name)".as_ptr(), |s| s.as_ptr().cast());
            Some((Capture::Lua(uv), name))
        } else {
            let slot = f.c_upvalue(n)?;
            Some((Capture::Host(f.value.gc, slot), c"".as_ptr()))
        }
    }
}

pub(crate) fn id(s: &lua_State, idx: i32, n: i32) -> *mut c_void {
    match lookup(s, idx, n) {
        Some((Capture::Lua(uv), _)) => uv.cast(),
        Some((Capture::Host(_, slot), _)) => slot.cast(),
        None => null_mut(),
    }
}
pub(crate) fn get(s: &mut lua_State, idx: i32, n: i32) -> *const c_char {
    let Some((cell, name)) = lookup(s, idx, n) else {
        return null();
    };
    let v = unsafe {
        match cell {
            Capture::Lua(uv) => UpVal::read(uv),
            Capture::Host(_, slot) => slot.read(),
        }
    };
    s.push(v);
    name
}
pub(crate) fn set(s: &mut lua_State, idx: i32, n: i32) -> *const c_char {
    let Some((cell, name)) = lookup(s, idx, n) else {
        return null();
    };
    if s.top_index() <= s.base_index() {
        return null();
    }
    unsafe {
        let arg = s.top.ptr.sub(1);
        if !ldo::can_replace(s, arg) {
            return null();
        }
        let value = (*arg).get();
        match cell {
            Capture::Lua(uv) => {
                UpVal::set(uv, value);
                lgc::upvalue_barrier(s, uv, value)
            }
            Capture::Host(owner, slot) => {
                slot.write(value);
                if value.tt & 64 != 0 {
                    lgc::object_barrier(s, owner, value.value.gc)
                }
            }
        }
        s.top.ptr = arg;
    }
    name
}
pub(crate) fn join(s: &mut lua_State, a: i32, i: i32, b: i32, j: i32) {
    let Some(dst) = s.value(a).and_then(TValue::lua_closure) else {
        return;
    };
    let Some(index) = usize::try_from(i).ok().and_then(|x| x.checked_sub(1)) else {
        return;
    };
    let Some((Capture::Lua(src), _)) = lookup(s, b, j) else {
        return;
    };
    unsafe {
        if LClosure::bind(dst, index, src).is_some() {
            lgc::object_barrier(s, dst.cast(), src.cast())
        }
    }
}
