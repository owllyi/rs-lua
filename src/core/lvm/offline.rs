//! Compatibility adapter for the validated, integer-only Proto API.
//! The ordinary VM executes all instructions. A count hook suspends the
//! isolated state so Rust observers run outside the C boundary and can
//! unwind or recursively start another trace.
use super::*;
use crate::core::{
    lhooks::{MASKCOUNT, install_hook, lua_Debug},
    lresume::{resume_thread, rs_yieldk_impl},
    lstate::{close_state, lua_State, new_state},
};
use crate::ffi::lua::{LUA_ERRMEM, LUA_OK, LUA_YIELD};
use std::ffi::c_void;
use std::ptr::null_mut;

struct Owner(*mut lua_State);

impl Drop for Owner {
    fn drop(&mut self) {
        // SAFETY: the state is private and suspended or stopped. It never
        // contains user callbacks, libraries or foreign resources.
        unsafe { close_state(self.0) }
    }
}

unsafe extern "C" fn alloc(_: *mut c_void, p: *mut c_void, _: usize, n: usize) -> *mut c_void {
    // SAFETY: this allocator services the entire private state lifetime.
    unsafe { crate::libs::lauxlib::system_alloc(p, n) }
}

#[cfg(feature = "c-api")]
unsafe extern "C" fn pause(l: *mut lua_State, _: *mut lua_Debug) {
    // A yield inside a count hook sets a flag and returns normally.
    unsafe { rs_yieldk_impl(l, 0, 0, None) };
}

#[cfg(not(feature = "c-api"))]
unsafe extern "C" fn pause(l: *mut lua_State, _: *const lua_Debug) -> std::ffi::c_int {
    unsafe { rs_yieldk_impl(l, 0, 0, None) }
}

type Observer<'a> = dyn FnMut(usize, u32, Option<i64>) + 'a;

pub(super) fn execute(
    proto: &Proto,
    mut observer: Option<&mut Observer<'_>>,
) -> Result<i64, ChunkError> {
    use ChunkError::*;
    if proto.code.is_empty() {
        return Err(MissingReturn);
    }
    // SAFETY: alloc needs no context. The owner outlives every resume.
    let l = unsafe { new_state(Some(alloc), null_mut(), 0) };
    if l.is_null() {
        return Err(OutOfMemory);
    }
    let _owner = Owner(l);
    let s = unsafe { &mut *l };
    let closure = s.materialize(proto, None).ok_or(OutOfMemory)?;
    super::validate::executable(closure)?;
    s.push(closure);
    // A non-integer constant is an error only when actually loaded.
    // Use the same observer to enforce this diagnostic for such inputs.
    if observer.is_some() || proto.constants.iter().any(|k| k.integer().is_err()) {
        install_hook(s, Some(pause), MASKCOUNT.into(), 1);
    }
    loop {
        let mut n = 0;
        // SAFETY: no state borrow crosses resume. The validated subset
        // has no calls and can only suspend at the installed count hook.
        let status = unsafe { resume_thread(l, null_mut(), 0, &mut n) };
        let s = unsafe { &*l };
        match status {
            LUA_OK if n == 1 => {
                return s
                    .slot(s.top_index() - 1)
                    .as_integer()
                    .ok_or(Unsupported("expected an integer result"));
            }
            LUA_OK => return Err(Unsupported("expected one result")),
            LUA_ERRMEM => return Err(OutOfMemory),
            _ => (),
        }
        let pc = unsafe {
            if !(*s.ci).is_lua() {
                return Err(MissingReturn);
            }
            let p = (*closure.lua_closure().ok_or(MissingReturn)?).prototype;
            crate::core::lhooks::position(p, (*s.ci).state.lua.savedpc)
                .ok()
                .and_then(|x| x.checked_sub(1))
                .ok_or(MissingReturn)?
        };
        let i = *proto.code.get(pc).ok_or(MissingReturn)?;
        let reg = |r: usize| {
            let at = s.base_index() + r;
            (at < s.top_index())
                .then(|| s.slot(at))
                .and_then(|v| v.as_integer())
        };
        if status == LUA_YIELD
            && let Some(hook) = &mut observer
        {
            hook(pc, i.0, reg(0));
        }
        // The public API rejects non-integer operands even when a normal
        // Lua program could convert them. No value or PC is written here.
        match i.op() {
            OP_LOADK => {
                proto.constants[i.bx()].integer()?;
            }
            OP_MMBIN => return Err(Unsupported("__add metamethod")),
            OP_FORPREP | OP_FORLOOP => {
                for r in i.a()..=i.a() + 2 {
                    reg(r).ok_or(Unsupported("non-integer loop operand"))?;
                }
                if i.op() == OP_FORPREP && reg(i.a() + 2) == Some(0) {
                    return Err(Unsupported("zero for step"));
                }
            }
            _ => {}
        }
        if status != LUA_YIELD {
            return Err(MissingReturn);
        }
    }
}
