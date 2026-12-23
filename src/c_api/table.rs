//! Table operands stay rooted in the caller until lookup or assignment finishes.
use crate::core::{
    Table,
    lapi::{api_raw_put, oom},
    lstate::lua_State,
};
use crate::defs::lobject::{TValue, Value};
use crate::ffi::lua::*;
#[cfg(feature = "c-api")]
use std::ffi::c_char;
use std::ffi::{c_int, c_void};

#[unsafe(no_mangle)]
unsafe extern "C" fn rs_createtable(l: *mut lua_State, narr: c_int, nrec: c_int) -> c_int {
    let l = crate::core::active::resolve(l);
    let s = unsafe { &mut *l };
    let Some(v) = s.create_table::<true>(narr as usize, nrec as usize) else {
        return oom(s);
    };
    s.push(v);
    s.luaC_checkGC();
    0
}
#[cfg(feature = "c-api")]
#[unsafe(no_mangle)]
unsafe extern "C" fn rs_next(l: *mut lua_State, idx: c_int) -> c_int {
    let l = crate::core::active::resolve(l);
    let s = unsafe { &mut *l };
    let t = s
        .value(idx)
        .and_then(TValue::table)
        .expect("table index required");
    let at = s.top - 1;
    match unsafe { (*t).luaH_next(s.slot(at)) } {
        Ok(Some((k, v))) => {
            s.put(at, k);
            s.push(v);
            1
        }
        Ok(None) => {
            s.top = at;
            0
        }
        Err(reason) => -crate::core::lvm::runtime::error(s, reason),
    }
}
fn rawget(s: &mut lua_State, idx: c_int, k: TValue, pop: usize) -> c_int {
    let t = s
        .value(idx)
        .and_then(TValue::table)
        .expect("table index required");
    let value = unsafe { (*t).luaH_get(k) };
    s.top -= pop;
    s.push(value);
    c_int::from(value.tt & 15)
}

#[unsafe(no_mangle)]
unsafe extern "C" fn lua_rawgeti(l: *mut lua_State, idx: c_int, key: lua_Integer) -> c_int {
    let l = crate::core::active::resolve(l);
    let s = unsafe { &mut *l };
    let Some(t) = s.stack_value(idx).and_then(TValue::table) else {
        return rawgeti_slow(s, idx, key);
    };
    // SAFETY: the stack roots the table. Neither lookup allocates or
    // enters the VM, and pushing the copy cannot resize the table.
    let table = unsafe { &*t };
    let Some(v) = table.array_value(key) else {
        return rawgeti_hash(s, table, key);
    };
    s.push(v);
    c_int::from(v.tt & 15)
}

#[inline(never)]
fn rawgeti_hash(s: &mut lua_State, t: &Table, key: lua_Integer) -> c_int {
    let v = t.hash_integer(key);
    s.push(v);
    c_int::from(v.tt & 15)
}

#[inline(never)]
fn rawgeti_slow(s: &mut lua_State, idx: c_int, key: lua_Integer) -> c_int {
    rawget(s, idx, TValue::integer(key), 0)
}

#[unsafe(no_mangle)]
unsafe extern "C" fn lua_rawget(l: *mut lua_State, idx: c_int) -> c_int {
    let l = crate::core::active::resolve(l);
    let s = unsafe { &mut *l };
    rawget(s, idx, s.slot(s.top - 1), 1)
}
#[unsafe(no_mangle)]
unsafe extern "C" fn lua_rawgetp(l: *mut lua_State, idx: c_int, p: *const c_void) -> c_int {
    let l = crate::core::active::resolve(l);
    rawget(
        unsafe { &mut *l },
        idx,
        TValue {
            tt: LUA_TLIGHTUSERDATA,
            value: Value { p: p.cast_mut() },
        },
        0,
    )
}

fn rawset(s: &mut lua_State, idx: c_int, k: TValue, pop: usize) -> c_int {
    let t = s
        .value(idx)
        .and_then(TValue::table)
        .expect("table index required");
    let v = s.slot(s.top - 1);
    if let Err(rc) = api_raw_put(s, t, k, v) {
        return rc;
    }
    s.top -= pop;
    0
}

#[unsafe(no_mangle)]
unsafe extern "C" fn rs_rawseti(l: *mut lua_State, idx: c_int, key: lua_Integer) -> c_int {
    let l = crate::core::active::resolve(l);
    let s = unsafe { &mut *l };
    if let Some(t) = s.stack_value(idx).and_then(TValue::table) {
        let v = s.slot(s.top - 1);
        // Scalar values require neither a generational nor a marking
        // barrier. Keep the ordinary path for objects and table growth.
        // SAFETY: the table is rooted at idx. No callback or allocation
        // occurs while try_setint updates an existing slot.
        if v.gc_object().is_none() && unsafe { (*t).try_setint(s.alloc, key, v) } {
            s.top -= 1;
            return 0;
        }
    }
    rawseti_slow(s, idx, key)
}

#[inline(never)]
fn rawseti_slow(s: &mut lua_State, idx: c_int, key: lua_Integer) -> c_int {
    let t = s
        .value(idx)
        .and_then(TValue::table)
        .expect("table index required");
    let v = s.slot(s.top - 1);
    // No allocation or metamethod can intervene on an existing integer slot.
    // Growth, deletion and the cached length boundary retain the normal path.
    if unsafe { (*t).try_setint(s.alloc, key, v) } {
        s.heap.barrier(v);
    } else if let Err(rc) = api_raw_put(s, t, TValue::integer(key), v) {
        return rc;
    }
    s.top -= 1;
    0
}
#[unsafe(no_mangle)]
unsafe extern "C" fn rs_rawset(l: *mut lua_State, idx: c_int) -> c_int {
    let l = crate::core::active::resolve(l);
    let s = unsafe { &mut *l };
    rawset(s, idx, s.slot(s.top - 2), 2)
}
#[unsafe(no_mangle)]
unsafe extern "C" fn rs_rawsetp(l: *mut lua_State, idx: c_int, p: *const c_void) -> c_int {
    let l = crate::core::active::resolve(l);
    rawset(
        unsafe { &mut *l },
        idx,
        TValue {
            tt: LUA_TLIGHTUSERDATA,
            value: Value { p: p.cast_mut() },
        },
        1,
    )
}

#[cfg(feature = "c-api")]
mod indexing {
    use super::*;
    use crate::core::ltm::{luaV_get, luaV_set_mode};
    fn object(s: &lua_State, idx: c_int) -> TValue {
        if idx == 0 {
            // Private selector for the C wrappers of getglobal/setglobal.
            let r = s.registry.table().unwrap();
            unsafe { (*r).luaH_getint(2) }
        } else {
            s.value(idx).expect("expected object")
        }
    }
    unsafe fn get(
        l: *mut lua_State,
        obj: TValue,
        key: TValue,
        pop: usize,
        ty: *mut c_int,
    ) -> c_int {
        match unsafe { luaV_get(l, obj, key) } {
            Ok(v) => {
                let s = unsafe { &mut *l };
                s.top -= pop;
                s.push(v);
                unsafe { ty.write((v.tt & 15).into()) };
                LUA_OK
            }
            Err(rc) => rc,
        }
    }
    unsafe fn set(l: *mut lua_State, obj: TValue, key: TValue, value: TValue, pop: usize) -> c_int {
        match unsafe { luaV_set_mode::<true>(l, obj, key, value) } {
            Ok(()) => {
                unsafe { (*l).top -= pop };
                LUA_OK
            }
            Err(rc) => rc,
        }
    }
    #[unsafe(no_mangle)]
    unsafe extern "C" fn rs_getfield(
        l: *mut lua_State,
        idx: c_int,
        name: *const c_char,
        ty: *mut c_int,
    ) -> c_int {
        let l = crate::core::active::resolve(l);
        let s = unsafe { &mut *l };
        let Some(key) = (unsafe { s.luaS_new(name) }) else {
            return oom(s);
        };
        // Resolve relative indices first. During __index the key must be
        // rooted and visible in the caller's last slot (lua_getlocal).
        let obj = object(s, idx);
        s.push(key);
        unsafe { get(l, obj, key, 1, ty) }
    }
    #[unsafe(no_mangle)]
    unsafe extern "C" fn rs_setfield(l: *mut lua_State, idx: c_int, name: *const c_char) -> c_int {
        let l = crate::core::active::resolve(l);
        let s = unsafe { &mut *l };
        let Some(key) = (unsafe { s.luaS_new(name) }) else {
            return oom(s);
        };
        let obj = object(s, idx);
        let value = s.slot(s.top - 1);
        // Unlike lua_settable, auxsetstr puts the key above the value.
        s.push(key);
        unsafe { set(l, obj, key, value, 2) }
    }
    #[unsafe(no_mangle)]
    unsafe extern "C" fn rs_gettable(
        l: *mut lua_State,
        idx: c_int,
        n: lua_Integer,
        stack: bool,
        ty: *mut c_int,
    ) -> c_int {
        let l = crate::core::active::resolve(l);
        let s = unsafe { &*l };
        let key = if stack {
            s.slot(s.top - 1)
        } else {
            TValue::integer(n)
        };
        unsafe { get(l, object(s, idx), key, usize::from(stack), ty) }
    }
    #[unsafe(no_mangle)]
    unsafe extern "C" fn rs_settable(
        l: *mut lua_State,
        idx: c_int,
        n: lua_Integer,
        stack: bool,
    ) -> c_int {
        let l = crate::core::active::resolve(l);
        let s = unsafe { &*l };
        let key = if stack {
            s.slot(s.top - 2)
        } else {
            TValue::integer(n)
        };
        unsafe {
            set(
                l,
                object(s, idx),
                key,
                s.slot(s.top - 1),
                1 + usize::from(stack),
            )
        }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn lua_getmetatable(l: *mut lua_State, idx: c_int) -> c_int {
    let l = crate::core::active::resolve(l);
    let s = unsafe { &mut *l };
    let mt = s.metatable(s.value(idx).unwrap_or(TValue::NIL));
    if mt.tt == LUA_TNIL {
        return 0;
    }
    s.push(mt);
    1
}
#[unsafe(no_mangle)]
unsafe extern "C" fn lua_setmetatable(l: *mut lua_State, idx: c_int) -> c_int {
    let l = crate::core::active::resolve(l);
    let s = unsafe { &mut *l };
    let obj = s.value(idx).expect("object index required");
    let mt = s.slot(s.top - 1);
    assert!(mt.tt == LUA_TNIL || mt.table().is_some());
    s.set_metatable(obj, mt);
    s.top -= 1;
    1
}
