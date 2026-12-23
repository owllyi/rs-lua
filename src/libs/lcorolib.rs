//! Coroutine library. Never hold a Rust borrow of either state during a
//! child resume or close. The child can collect, re-enter, or move either stack.
use super::lcheck::type_error;
use crate::{
    core::{
        lresume::{FORWARD, resume_thread, rs_closethread_impl, rs_yieldk_impl, yieldable},
        lstate::move_values,
        lstate::{lua_State, rs_newthread_impl},
        lvm::runtime::{error, memory},
    },
    defs::lobject::TValue,
    ffi::lua::*,
};
use std::ffi::c_int;

#[allow(
    improper_ctypes,
    reason = "lua_State is passed to C as an opaque pointer"
)]
#[cfg(feature = "c-api")]
unsafe extern "C" {
    fn rs_co_create(l: *mut lua_State) -> c_int;
    fn rs_co_resume(l: *mut lua_State) -> c_int;
    fn rs_co_running(l: *mut lua_State) -> c_int;
    fn rs_co_status(l: *mut lua_State) -> c_int;
    fn rs_co_wrap(l: *mut lua_State) -> c_int;
    pub(crate) fn rs_co_yield(l: *mut lua_State) -> c_int;
    fn rs_co_isyieldable(l: *mut lua_State) -> c_int;
    fn rs_co_close(l: *mut lua_State) -> c_int;
    fn rs_co_auxwrap(l: *mut lua_State) -> c_int;
}
const ENTRIES: &[(&[u8], lua_CFunction)] = &[
    (b"create", rs_co_create),
    (b"resume", rs_co_resume),
    (b"running", rs_co_running),
    (b"status", rs_co_status),
    (b"wrap", rs_co_wrap),
    (b"yield", rs_co_yield),
    (b"isyieldable", rs_co_isyieldable),
    (b"close", rs_co_close),
];

fn open(s: &mut lua_State) -> Result<c_int, c_int> {
    let obj = s
        .create_table::<true>(0, ENTRIES.len())
        .ok_or_else(|| memory(s))?;
    s.push(obj);
    let table = obj.table().unwrap();
    for &(name, entry) in ENTRIES {
        let k = s.api_string(name).ok_or_else(|| memory(s))?;
        let v = s.luaF_newCclosure(entry, 0).unwrap();
        unsafe { (*table).luaH_set(s.alloc, k, v) }.ok_or_else(|| memory(s))?;
        s.heap.barrier(k);
    }
    s.luaC_checkGC();
    Ok(1)
}

unsafe fn thread(l: *mut lua_State, optional: bool) -> Result<*mut lua_State, c_int> {
    let s = unsafe { &*l };
    if optional && s.top == s.base {
        return Ok(l);
    }
    s.stack_value(1)
        .and_then(TValue::as_thread)
        .map(|co| {
            if co == l {
                l
            } else {
                crate::core::active::resolve(co)
            }
        })
        .ok_or_else(|| unsafe { type_error(l, 1, b"thread") })
}

unsafe fn create(l: *mut lua_State, wrap: bool) -> Result<c_int, c_int> {
    let s = unsafe { &*l };
    let Some(_) = s.stack_value(1).filter(|v| v.tt & 15 == LUA_TFUNCTION) else {
        return Err(unsafe { type_error(l, 1, b"function") });
    };
    let co = unsafe { rs_newthread_impl(l) };
    if co.is_null() {
        return Err(LUA_ERRMEM);
    }
    unsafe {
        // luaB_cocreate reads slot 1 after lua_newthread. A finalizer
        // can replace that slot and release the original function.
        let entry = (&*l).stack_value(1).unwrap_or(TValue::NIL);
        (*co).push(entry);
    }
    if wrap {
        let s = unsafe { &mut *l };
        let wrapped = s
            .try_alloc(|s| s.luaF_newCclosure(rs_co_auxwrap, 1))
            .ok_or_else(|| memory(s))?;
        s.push(wrapped);
        s.luaC_checkGC();
    }
    Ok(1)
}

#[derive(PartialEq)]
enum State {
    Running,
    Dead,
    Suspended,
    Normal,
}
unsafe fn state(l: *mut lua_State, co: *mut lua_State) -> State {
    if co == l {
        return State::Running;
    }
    let t = unsafe { &*co };
    match t.status {
        LUA_YIELD => State::Suspended,
        LUA_OK if t.depth != 0 => State::Normal,
        LUA_OK if t.top > t.base => State::Suspended,
        _ => State::Dead,
    }
}

unsafe fn close(l: *mut lua_State) -> Result<c_int, c_int> {
    let co = unsafe { thread(l, true)? };
    match unsafe { state(l, co) } {
        State::Normal => {
            return Err(error(
                unsafe { &mut *l },
                b"cannot close a normal coroutine",
            ));
        }
        State::Running if unsafe { (&*l).main } == co => {
            return Err(error(unsafe { &mut *l }, b"cannot close main thread"));
        }
        _ => {}
    }
    let rc = unsafe { rs_closethread_impl(co, l) };
    if rc < 0 {
        return Err(-rc);
    }
    unsafe {
        (*l).push(TValue::boolean(rc == LUA_OK));
    }
    if rc != LUA_OK {
        unsafe { move_values(co, l, 1) };
        return Ok(2);
    }
    Ok(1)
}

unsafe fn auxresume(
    l: *mut lua_State,
    co: *mut lua_State,
    n: c_int,
    wrap: bool,
) -> Result<c_int, c_int> {
    if !unsafe { (*co).reserve(n as usize + 1) } {
        return Err(error(unsafe { &mut *l }, b"too many arguments to resume"));
    }
    unsafe {
        // Only the arguments are part of the public lua_checkstack grant.
        (*co).note_reservation(n as usize);
        if n != 0 {
            move_values(l, co, n);
        }
    }
    let mut count = 0;
    let rc = unsafe { resume_thread(co, l, n, &mut count) };
    if rc == FORWARD {
        return Err(FORWARD);
    }
    if matches!(rc, LUA_OK | LUA_YIELD) {
        if !unsafe { (*l).reserve_results(count as usize + 1) } {
            unsafe {
                (*co).top -= count as usize;
            }
            return Err(error(unsafe { &mut *l }, b"too many results to resume"));
        }
        unsafe {
            // Reserve_results already includes the success flag. Push it
            // first so the returned values move only once.
            if !wrap {
                (*l).push(TValue::boolean(true));
            }
            move_values(co, l, count);
        }
        Ok(count)
    } else {
        unsafe {
            move_values(co, l, 1);
        }
        Err(rc)
    }
}

unsafe fn resume(l: *mut lua_State, wrap: bool) -> Result<c_int, c_int> {
    let s = unsafe { &*l };
    let n = (s.top - s.base) as c_int;
    let co = if wrap {
        s.value(LUA_REGISTRYINDEX - 1)
            .and_then(TValue::as_thread)
            .map(|co| {
                if co == l {
                    l
                } else {
                    crate::core::active::resolve(co)
                }
            })
            .ok_or_else(|| error(unsafe { &mut *l }, b"invalid wrapped coroutine"))?
    } else {
        unsafe { thread(l, false)? }
    };
    let outcome = unsafe { auxresume(l, co, n - c_int::from(!wrap), wrap) };
    if outcome == Err(FORWARD) {
        return Err(FORWARD);
    }
    if !wrap {
        if let Ok(count) = outcome {
            return Ok(count + 1);
        }
        let s = unsafe { &mut *l };
        let at = s.top - 1;
        s.push(s.slot(at));
        s.put(at, TValue::boolean(false));
        return Ok(2);
    }
    if let Ok(n) = outcome {
        return Ok(n);
    }
    let mut status = unsafe { (*co).status };
    if status > LUA_YIELD {
        status = unsafe { rs_closethread_impl(co, l) };
        unsafe {
            move_values(co, l, 1);
        }
    }
    let s = unsafe { &mut *l };
    if status != LUA_ERRMEM
        && let Some(text) = s.string_at(-1)
        && let Some((source, line)) = s.caller_location(1)
    {
        let source = &source[..source.iter().position(|&b| b == 0).unwrap_or(source.len())];
        let location = format!(":{line}: ");
        let bytes = text.as_bytes();
        let msg = [source, location.as_bytes(), bytes].concat();
        return Err(error(s, &msg));
    }
    Err(LUA_ERRRUN)
}
unsafe fn run(l: *mut lua_State, op: c_int) -> Result<c_int, c_int> {
    match op {
        0 => open(unsafe { &mut *l }),
        1 | 5 => unsafe { create(l, op == 5) },
        2 | 9 => unsafe { resume(l, op == 9) },
        3 => {
            let s = unsafe { &mut *l };
            s.push(s.identity());
            s.push(TValue::boolean(s.main == l));
            Ok(2)
        }
        4 => {
            let co = unsafe { thread(l, false)? };
            let name: &[u8] = match unsafe { state(l, co) } {
                State::Running => b"running",
                State::Normal => b"normal",
                State::Dead => b"dead",
                State::Suspended => b"suspended",
            };
            let s = unsafe { &mut *l };
            let text = s.api_string(name).ok_or_else(|| memory(s))?;
            s.push(text);
            Ok(1)
        }
        6 => {
            let n = unsafe { (*l).top - (*l).base };
            let rc = unsafe { rs_yieldk_impl(l, n as c_int, 0, None) };
            if rc == LUA_OK { Ok(0) } else { Err(rc) }
        }
        7 => {
            let co = unsafe { thread(l, true)? };
            let yes = yieldable(unsafe { &*co });
            unsafe {
                (*l).push(TValue::boolean(yes));
            }
            Ok(1)
        }
        8 => unsafe { close(l) },
        _ => unreachable!(),
    }
}

#[cfg(feature = "c-api")]
#[unsafe(no_mangle)]
unsafe extern "C" fn rs_co_run(l: *mut lua_State, op: c_int) -> c_int {
    let l = crate::core::active::resolve(l);
    unsafe { rs_co_run_impl(l, op) }
}

unsafe fn rs_co_run_impl(l: *mut lua_State, op: c_int) -> c_int {
    unsafe { run(l, op) }.unwrap_or_else(|status| -status)
}

#[cfg(not(feature = "c-api"))]
macro_rules! direct {
    ($($name:ident = $op:literal),+) => {$(
        pub(crate) unsafe extern "C" fn $name(l:*mut lua_State)->c_int {
            unsafe {rs_co_run_impl(l,$op)}
        }
    )+}
}
#[cfg(not(feature = "c-api"))]
direct!(
    rs_co_open = 0,
    rs_co_create = 1,
    rs_co_resume = 2,
    rs_co_running = 3,
    rs_co_status = 4,
    rs_co_wrap = 5,
    rs_co_yield = 6,
    rs_co_isyieldable = 7,
    rs_co_close = 8,
    rs_co_auxwrap = 9
);
