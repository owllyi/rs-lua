//! Metafield lookup and value formatting for the auxiliary library.
//! Lookup is raw. Calling a metamethod may re-enter Lua, relocate the
//! stack or propagate an error object through the protected call boundary.
use super::lcheck::{Text, fail_memory};
use crate::core::string_view;
use crate::{
    core::{
        lapi::type_name, ldo::luaD_callnoyield, lstate::lua_State, luserdata::object_pointer,
        lvm::runtime::memory,
    },
    defs::lobject::TValue,
    ffi::lua::*,
};
use std::ffi::{CStr, c_int};

pub(crate) fn metafield(
    s: &mut lua_State,
    object: TValue,
    event: &[u8],
) -> Result<Option<TValue>, c_int> {
    let meta = s.metatable(object);
    if meta.table().is_none() {
        return Ok(None);
    }
    // lua_pushstring checks GC while both the metatable and event are on
    // the stack. Finalizers can relocate the stack and update the field.
    if !s.reserve(2) {
        return Err(memory(s));
    }
    let top = s.top;
    s.push(meta);
    let Some(key) = s.api_string(event) else {
        s.top = top;
        return Err(memory(s));
    };
    s.push(key);
    s.luaC_checkGC();
    let field = s.slot(top).table().map_or(TValue::NIL, |mt| {
        // SAFETY: both operands are rooted and raw lookup cannot collect.
        unsafe { (*mt).luaH_get(s.slot(top + 1)) }
    });
    s.top = top;
    Ok((field.tt != LUA_TNIL).then_some(field))
}

#[cfg(feature = "c-api")]
#[unsafe(no_mangle)]
unsafe extern "C" fn rs_l_getmetafield(
    l: *mut lua_State,
    idx: c_int,
    event: *const c_char,
) -> c_int {
    let l = crate::core::active::resolve(l);
    let s = unsafe { &mut *l };
    let object = s.value(idx).unwrap_or(TValue::NIL);
    let event = unsafe { CStr::from_ptr(event) }.to_bytes();
    match metafield(s, object, event) {
        Err(rc) => -rc,
        Ok(None) => LUA_TNIL.into(),
        Ok(Some(v)) => {
            s.push(v);
            (v.tt & 15).into()
        }
    }
}

pub(crate) unsafe fn callmeta(l: *mut lua_State, idx: c_int, event: &[u8]) -> Result<bool, c_int> {
    let s = unsafe { &mut *l };
    let object = s.value(idx).unwrap_or(TValue::NIL);
    let Some(field) = metafield(s, object, event)? else {
        return Ok(false);
    };
    // Lookup reserved both slots. Re-read after finalizers, before pushing
    // the method changes the meaning of a negative index.
    let object = s.value(idx).unwrap_or(TValue::NIL);
    s.push(field);
    s.push(object);
    let rc = unsafe { luaD_callnoyield(l, 1, 1) };
    if rc == LUA_OK { Ok(true) } else { Err(rc) }
}

#[cfg(feature = "c-api")]
#[unsafe(no_mangle)]
unsafe extern "C" fn rs_l_callmeta(l: *mut lua_State, idx: c_int, event: *const c_char) -> c_int {
    let l = crate::core::active::resolve(l);
    let event = unsafe { CStr::from_ptr(event) }.to_bytes();
    unsafe { callmeta(l, idx, event) }.map_or_else(|rc| -rc, c_int::from)
}

fn pointer_string(s: &mut lua_State, idx: c_int, name: Option<TValue>) -> Result<(), c_int> {
    let kind = if let Some(p) = name.and_then(TValue::string) {
        unsafe { CStr::from_ptr(string_view(p).as_ptr().cast()) }
    } else {
        type_name(s.value(idx).map_or(LUA_TNONE, |v| (v.tt & 15).into()))
    };
    let mut result = Text::new(s);
    result.add(kind.to_bytes());
    result.add(b": ");
    result.pointer(object_pointer(s, idx).cast_mut());
    if result.push(s).is_null() {
        Err(fail_memory(s))
    } else {
        Ok(())
    }
}

#[cold]
fn bad_result(s: &mut lua_State) -> c_int {
    let mut msg = Text::new(s);
    msg.location(s, 1);
    msg.add(b"'__tostring' must return a string");
    msg.raise(s)
}

/// Push exactly one string on success without converting the source slot.
/// A numeric result returned by __tostring is converted like lua_tolstring.
pub(crate) unsafe fn tolstring(l: *mut lua_State, idx: c_int) -> Result<TValue, c_int> {
    let called = unsafe { callmeta(l, idx, b"__tostring")? };
    let s = unsafe { &mut *l };
    let v = if called {
        s.slot(s.top - 1)
    } else {
        s.value(idx).unwrap_or(TValue::NIL)
    };
    let mut buffer = [0u8; 64];
    if v.string().is_some() {
        if !called {
            s.push(v);
        }
        // Copying an existing string uses lua_pushvalue, with no GC check.
        return Ok(v);
    } else if let Some(len) = v.luaO_tostringbuff(&mut buffer) {
        let result = s.api_string(&buffer[..len]).ok_or_else(|| memory(s))?;
        if called {
            s.put(s.top - 1, result);
        } else {
            s.push(result);
        }
    } else if called {
        return Err(bad_result(s));
    } else {
        let literal: Option<&[u8]> = match s.value(idx).map(|v| v.tt & 15) {
            Some(LUA_TNIL) => Some(b"nil"),
            Some(LUA_TBOOLEAN) => Some(if v.truth() { b"true" } else { b"false" }),
            _ => None,
        };
        if let Some(bytes) = literal {
            let result = s.api_string(bytes).ok_or_else(|| memory(s))?;
            s.push(result);
        } else {
            let name = metafield(s, v, b"__name")?;
            pointer_string(s, idx, name)?;
        }
    }
    s.luaC_checkGC();
    Ok(s.slot(s.top - 1))
}

#[cfg(feature = "c-api")]
#[unsafe(no_mangle)]
unsafe extern "C" fn rs_l_tolstring(
    l: *mut lua_State,
    idx: c_int,
    len: *mut usize,
    result: *mut *const c_char,
) -> c_int {
    let l = crate::core::active::resolve(l);
    match unsafe { tolstring(l, idx) } {
        Err(rc) => rc,
        Ok(v) => {
            let p = v.string().unwrap();
            unsafe {
                if !len.is_null() {
                    len.write(string_view(p).len());
                }
                result.write(string_view(p).as_ptr().cast());
            }
            LUA_OK
        }
    }
}

#[cfg(feature = "c-api")]
use std::ffi::c_char;
