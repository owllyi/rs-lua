//! Shared stack descriptions for luaL_traceback and debug.traceback.
//! Preserve arbitrary bytes in source IDs and Lua names. A registry
//! metamethod may call Lua, raise an error, or relocate either stack.
use super::lcheck::{Text, fail_memory, loaded_name};

use crate::core::{lhooks::lua_Debug, lstate::lua_State};
use std::ffi::{CStr, c_int};

fn source(ar: &lua_Debug) -> &[u8] {
    CStr::from_bytes_until_nul(&ar.short_src)
        .unwrap()
        .to_bytes()
}

unsafe fn exported(
    l: *mut lua_State,
    from: *mut lua_State,
    ar: &lua_Debug,
    out: &mut Text,
) -> Result<bool, c_int> {
    // Root the inspected function on the output stack, never on a
    // suspended coroutine. An unrelated state cannot name its closures.
    let Some(f) = ar.function(unsafe { &*from }) else {
        return Ok(false);
    };
    if unsafe { (&*l).main != (&*from).main } {
        return Ok(false);
    }
    let s = unsafe { &mut *l };
    if !s.reserve(2) {
        return Err(fail_memory(s));
    }
    let top = s.top;
    s.push(f);
    let found = unsafe { loaded_name(l, f, out, b"function '")? };
    unsafe { (*l).top = top };
    Ok(found)
}

unsafe fn describe(
    l: *mut lua_State,
    from: *mut lua_State,
    ar: &lua_Debug,
    out: &mut Text,
) -> Result<(), c_int> {
    let kind = unsafe { CStr::from_ptr(ar.what) };
    if !ar.name.is_null() {
        out.add(unsafe { CStr::from_ptr(ar.namewhat) }.to_bytes());
        out.add(b" '");
        out.add(unsafe { CStr::from_ptr(ar.name) }.to_bytes());
        out.add(b"'");
    } else if kind == c"main" {
        out.add(b"main chunk");
    } else if unsafe { exported(l, from, ar, out)? } {
        out.add(b"'");
    } else if kind == c"C" {
        out.add(b"?");
    } else {
        out.add(b"function <");
        out.add(source(ar));
        out.add(b":");
        out.integer(ar.linedefined);
        out.add(b">");
    }
    Ok(())
}

pub(super) unsafe fn build(
    l: *mut lua_State,
    from: *mut lua_State,
    msg: Option<&[u8]>,
    mut level: c_int,
) -> Result<(), c_int> {
    const FIRST: c_int = 10;
    const LAST: c_int = 11;
    let mut out = Text::new(unsafe { &*l });
    if let Some(msg) = msg {
        out.add(msg);
        out.add(b"\n");
    }
    out.add(b"stack traceback:");
    // lastlevel returns the greatest visible zero-based level. The
    // sentinel at depth zero contributes no entry, even on an idle thread.
    // SAFETY: the source thread is rooted by the caller for this walk.
    let last = unsafe { (*from).calls.len() } as c_int - 1;
    let skip_at = level.saturating_add(FIRST);
    let truncate = last.saturating_sub(level) > FIRST + LAST;
    while let Some(mut ar) = lua_Debug::at(unsafe { &mut *from }, level) {
        if truncate && level == skip_at {
            let skipped = last - level - LAST;
            out.add(b"\n\t...\t(skipping ");
            out.integer(skipped);
            out.add(b" levels)");
            level += skipped;
        } else {
            ar.info(unsafe { &mut *from }, c"Slnt")?;
            out.add(b"\n\t");
            out.add(source(&ar));
            if ar.currentline > 0 {
                out.add(b":");
                out.integer(ar.currentline);
            }
            out.add(b": in ");
            unsafe { describe(l, from, &ar, &mut out)? };
            if ar.istailcall != 0 {
                out.add(b"\n\t(...tail calls...)");
            }
        }
        level += 1;
    }
    let s = unsafe { &mut *l };
    if out.push(s).is_null() {
        Err(fail_memory(s))
    } else {
        Ok(())
    }
}

#[cfg(feature = "c-api")]
#[unsafe(no_mangle)]
unsafe extern "C" fn rs_l_traceback(
    l: *mut lua_State,
    from: *mut lua_State,
    msg: *const c_char,
    level: c_int,
) -> c_int {
    let l = crate::core::active::resolve(l);
    let from = crate::core::active::resolve(from);
    let msg = (!msg.is_null()).then(|| unsafe { CStr::from_ptr(msg) }.to_bytes());
    unsafe { build(l, from, msg, level) }
        .err()
        .unwrap_or(LUA_OK)
}

// The interpreter installs this handler while the failing frames are still
// live. A __tostring returning a string supplies the entire diagnostic.
#[cfg(feature = "c-api")]
unsafe fn cli_message(l: *mut lua_State) -> Result<(), c_int> {
    let value = unsafe { (*l).stack_value(1) }.unwrap_or(crate::defs::lobject::TValue::NIL);
    let mut number = [0; 64];
    let message = if let Some(p) = value.string() {
        unsafe { CStr::from_ptr(string_view(p).as_ptr().cast()) }.to_bytes()
    } else if let Some(n) = value.luaO_tostringbuff(&mut number) {
        &number[..n]
    } else {
        if unsafe { super::lauxmeta::callmeta(l, 1, b"__tostring")? }
            && unsafe { (*l).stack_value(-1) }.is_some_and(|v| v.string().is_some())
        {
            return Ok(());
        }
        let s = unsafe { &mut *l };
        let mut fallback = Text::new(s);
        fallback.add(b"(error object is a ");
        fallback.add(crate::core::lapi::type_name((value.tt & 15).into()).to_bytes());
        fallback.add(b" value)");
        let p = fallback.push(s);
        if p.is_null() {
            return Err(fail_memory(s));
        }
        unsafe { CStr::from_ptr(p) }.to_bytes()
    };
    unsafe { build(l, l, Some(message), 1) }
}

#[cfg(feature = "c-api")]
#[unsafe(no_mangle)]
unsafe extern "C" fn rs_cli_message(l: *mut lua_State) -> c_int {
    let l = crate::core::active::resolve(l);
    unsafe { cli_message(l) }.err().unwrap_or(LUA_OK)
}

#[cfg(feature = "c-api")]
use {
    crate::{core::string_view, ffi::lua::*},
    std::ffi::c_char,
};
