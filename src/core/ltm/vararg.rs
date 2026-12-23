// Lua 5.5.1 ltm.c: visible vararg tables and hidden extra arguments.
use super::*;
use crate::core::{lfunc::RuntimeProto, lobject::tointegerns, ltable::runtime::assign};
use crate::defs::lobject::StackValue;

pub(in crate::core) unsafe fn adjust_varargs(
    l: *mut lua_State,
    ci: *mut CallInfo,
    p: *mut RuntimeProto,
) -> VmResult<()> {
    unsafe {
        let fixed = usize::from((*p).params);
        let slots = usize::from((*p).slots);
        if fixed >= slots {
            return Err(LUA_ERRRUN);
        }
        let func = (*ci).func.ptr;
        let top = (*l).top.ptr;
        if top <= func {
            return Err(LUA_ERRRUN);
        }
        let total = top.offset_from_unsigned(func) - 1;
        let extra = total.checked_sub(fixed).ok_or(LUA_ERRRUN)?;
        match (*p).flags & 3 {
            2 => {
                ldo::reserve(l, func, 1)?;
                let value = (*l).create_table::<true>(extra, 1).ok_or(LUA_ERRMEM)?;
                (*l).push(value);
                let table = value.table().ok_or(LUA_ERRRUN)?;
                let key = (*l).api_string(b"n").ok_or(LUA_ERRMEM)?;
                assign(l, table, key, TValue::integer(extra as i64)).ok_or(LUA_ERRMEM)?;
                for i in 0..extra {
                    let arg = (*(*ci).func.ptr.add(1 + fixed + i)).get();
                    assign(l, table, TValue::integer((i + 1) as i64), arg).ok_or(LUA_ERRMEM)?;
                }
                lua_State::check_gc(l);
                let table = (*(*l).top.ptr.sub(1)).get();
                (*(*ci).func.ptr.add(1 + fixed)).set(table);
            }
            1 => {
                let src = ldo::reserve(l, func, slots + 1)?;
                let dst = (*l).top.ptr;
                StackValue::move_value(dst, src);
                for i in 1..=fixed {
                    StackValue::move_value(dst.add(i), src.add(i));
                    (*src.add(i)).set_nil();
                }
                (*ci).state.lua.nextraargs = extra as i32;
                (*ci).func.ptr = dst;
                (*ci).top.ptr = dst.add(1 + slots);
                (*l).top.ptr = dst.add(1 + fixed);
                (*(*l).top.ptr).set_nil();
            }
            _ => return Err(LUA_ERRRUN),
        }
        Ok(())
    }
}

unsafe fn hidden(l: *mut lua_State, ci: *mut CallInfo) -> VmResult<usize> {
    unsafe {
        let count = usize::try_from((*ci).state.lua.nextraargs).map_err(|_| LUA_ERRRUN)?;
        if count > (*ci).func.ptr.offset_from_unsigned((*l).stack.ptr) {
            return Err(LUA_ERRRUN);
        }
        Ok(count)
    }
}

pub(in crate::core) unsafe fn get_vararg(
    l: *mut lua_State,
    ci: *mut CallInfo,
    key: TValue,
) -> VmResult<TValue> {
    unsafe {
        let n = hidden(l, ci)?;
        if let Some(i) = tointegerns(key) {
            let pos = (i as u64).wrapping_sub(1);
            if pos < n as u64 {
                return Ok((*(*ci).func.ptr.sub(n - pos as usize)).get());
            }
        } else if key.string_view().is_some_and(|s| s.as_bytes() == b"n") {
            return Ok(TValue::integer(n as i64));
        }
        Ok(TValue::NIL)
    }
}

pub(in crate::core) unsafe fn get_varargs(
    l: *mut lua_State,
    ci: *mut CallInfo,
    a: usize,
    wanted: i32,
    vatab: Option<usize>,
) -> VmResult<()> {
    unsafe {
        let cl = (*(*ci).func.ptr).get().lua_closure().ok_or(LUA_ERRRUN)?;
        let slots = usize::from((*(*cl).prototype).slots);
        if a > slots {
            return Err(LUA_ERRRUN);
        }
        let (table, n) = if let Some(index) = vatab {
            if index >= slots {
                return Err(LUA_ERRRUN);
            }
            let t = (*(*ci).func.ptr.add(index + 1))
                .get()
                .table()
                .ok_or(LUA_ERRRUN)?;
            let key = (*l).api_string(b"n").ok_or(LUA_ERRMEM)?;
            let count = (*t)
                .luaH_getshort(key)
                .as_integer()
                .filter(|&n| (0..=i64::from(i32::MAX / 2)).contains(&n))
                .ok_or_else(|| ldebug::run_error(l, b"vararg table has no proper 'n'"))?;
            (Some(t), count as usize)
        } else {
            (None, hidden(l, ci)?)
        };
        let mut dst = (*ci).func.ptr.add(1 + a);
        let count = if wanted < 0 {
            dst = ldo::reserve(l, dst, n)?;
            (*l).top.ptr = dst.add(n);
            n
        } else {
            if wanted as usize > slots - a {
                return Err(LUA_ERRRUN);
            }
            wanted as usize
        };
        let used = n.min(count);
        for i in 0..used {
            let v = match table {
                Some(t) => (*t).luaH_getint((i + 1) as i64),
                None => (*(*ci).func.ptr.sub(n - i)).get(),
            };
            (*dst.add(i)).set(v);
        }
        for i in used..count {
            (*dst.add(i)).set_nil()
        }
        Ok(())
    }
}
