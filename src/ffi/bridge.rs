use super::lua::*;
use crate::core::lstate::lua_State;
use std::ffi::c_int;

#[cfg(feature = "c-api")]
unsafe extern "C" {
    fn rs_invoke_c(l: *mut c_void, f: lua_CFunction) -> c_int;
}

/// The callback may re-enter arbitrary supported API functions, resize the
/// stack and throw. The C guard catches the jump before returning here.
pub(crate) unsafe fn invoke_c(l: *mut lua_State, f: lua_CFunction) -> Result<usize, c_int> {
    // SAFETY: the guard catches foreign transfers before this scope exits.
    unsafe {
        crate::core::active::scope(l, &[], || {
            #[cfg(not(feature = "c-api"))]
            {
                callback_result(f(l))
            }
            #[cfg(feature = "c-api")]
            callback_result(rs_invoke_c(l.cast(), f))
        })
    }
}

#[inline]
pub(crate) fn callback_result(value: c_int) -> Result<usize, c_int> {
    if value < 0 {
        Err(-value)
    } else {
        Ok(value as usize)
    }
}

#[cfg(feature = "c-api")]
#[unsafe(no_mangle)]
unsafe extern "C" fn rs_prepare_panic(l: *mut lua_State, status: c_int) -> Option<lua_CFunction> {
    unsafe { crate::core::ldo::luaD_unprotected(l, status) };
    // A closer may have installed a different panic callback.
    let s = unsafe { &*l };
    s.panic_handler()
}

#[cfg(feature = "c-api")]
use std::ffi::c_char;
#[cfg(feature = "c-api")]
type lua_Reader = unsafe extern "C" fn(*mut lua_State, *mut c_void, *mut usize) -> *const c_char;
#[cfg(feature = "c-api")]
unsafe extern "C" {
    fn rs_read_piece(
        l: *mut c_void,
        reader: lua_Reader,
        ud: *mut c_void,
        p: *mut *const c_char,
        len: *mut usize,
    ) -> c_int;
}
#[cfg(feature = "c-api")]
#[unsafe(no_mangle)]
unsafe extern "C" fn rs_load(
    l: *mut lua_State,
    reader: lua_Reader,
    ud: *mut c_void,
    name: *const c_char,
    mode: *const c_char,
) -> c_int {
    // The collector can run finalizers before the first reader invocation.
    // Do not pay new debt set by a reader at EOF on the way out.
    unsafe { (*l).luaC_checkGC() };
    let top = unsafe { (*l).top_index() };
    let mut status = LUA_OK;
    let state = l.cast();
    let mut next = || {
        let mut p = std::ptr::null();
        let mut len = 0;
        status = unsafe { rs_read_piece(state, reader, ud, &mut p, &mut len) };
        if status != LUA_OK || p.is_null() || len == 0 {
            &[][..]
        } else {
            unsafe { std::slice::from_raw_parts(p.cast::<u8>(), len) }
        }
    };
    let piece = next();
    let mut owned = crate::core::lzio::ReaderBuffer::new(unsafe { &*l });
    let fixed = if unsafe { crate::core::lapi::fixed_mode(piece, mode) } {
        // In this mode every piece remains live after the callback returns.
        // No borrow of the state or unrooted prototype crosses a call.
        Some(crate::core::lundump::FixedChunk::read(piece, next))
    } else {
        if let Some(&first) = piece.first()
            && !mode.is_null()
            && !unsafe { std::ffi::CStr::from_ptr(mode) }
                .to_bytes()
                .contains(if first == 0x1b { &b'b' } else { &b't' })
        {
            // A mode mismatch is final after the first byte.
            let s = unsafe { &mut *l };
            s.set_top(top);
            return unsafe { s.parse_buffer(piece, name, mode) };
        }
        if !piece.is_empty() {
            // Copy every piece before another callback can release it.
            let append = |buf: &mut crate::core::lzio::ReaderBuffer, bytes: &[u8]| {
                buf.append(unsafe { &mut *l }, bytes).ok_or(())
            };
            let result = append(&mut owned, piece).and_then(|()| {
                owned.finish(|buf| {
                    let bytes = next();
                    if bytes.is_empty() {
                        return Ok(false);
                    }
                    append(buf, bytes)?;
                    Ok(true)
                })
            });
            if result.is_err() {
                let s = unsafe { &mut *l };
                s.set_top(top);
                crate::core::lapi::oom(s);
                return LUA_ERRMEM;
            }
        }
        None
    };
    let s = unsafe { &mut *l };
    if status == crate::core::lresume::FORWARD {
        // No error value was pushed on this intermediate reader's stack.
        s.set_top(top);
        return status;
    }
    if status != LUA_OK {
        // The reader has its own protected boundary. Allocation failure
        // leaves live operands untouched, so supply the reserved object here.
        let error = if status == LUA_ERRMEM {
            s.memory_error()
        } else {
            s.slot(s.top_index() - 1)
        };
        s.set_top(top);
        s.push(error);
        return status;
    }
    s.set_top(top);
    match fixed {
        Some(chunk) => unsafe { s.load_fixed(chunk, name) },
        None => unsafe { s.parse_buffer(owned.bytes(), name, mode) },
    }
}

#[cfg(feature = "c-api")]
use std::ffi::c_void;
