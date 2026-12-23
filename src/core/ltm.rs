// Lua 5.5.1 ltm.c, lvm.c. Indices must follow TMS in ltm.h.
use super::{
    ldebug,
    ldo::{self, VmResult},
    lstate::{CallInfo, lua_State},
    ltable::SetResult,
};
use crate::{defs::lobject::TValue, ffi::lua::*};
pub(crate) const TM_INDEX: usize = 0;
pub(crate) const TM_NEWINDEX: usize = 1;
pub(crate) const TM_GC: usize = 2;
pub(crate) const TM_MODE: usize = 3;
pub(crate) const TM_LEN: usize = 4;
pub(crate) const TM_EQ: usize = 5;
pub(crate) const TM_ADD: usize = 6;
pub(crate) const TM_UNM: usize = 18;
pub(crate) const TM_LT: usize = 20;
pub(crate) const TM_LE: usize = 21;
pub(crate) const TM_CONCAT: usize = 22;
pub(crate) const TM_CALL: usize = 23;
pub(crate) const TM_CLOSE: usize = 24;
const MAXTAGLOOP: usize = 2000;
const NAMES: [&[u8]; 25] = [
    b"__index",
    b"__newindex",
    b"__gc",
    b"__mode",
    b"__len",
    b"__eq",
    b"__add",
    b"__sub",
    b"__mul",
    b"__mod",
    b"__pow",
    b"__div",
    b"__idiv",
    b"__band",
    b"__bor",
    b"__bxor",
    b"__shl",
    b"__shr",
    b"__unm",
    b"__bnot",
    b"__lt",
    b"__le",
    b"__concat",
    b"__call",
    b"__close",
];

pub(super) unsafe fn init(l: *mut lua_State) -> VmResult<()> {
    unsafe {
        let g = (*l).global;
        for (i, name) in NAMES.iter().enumerate() {
            let value = (*l).luaS_newlstr(name).ok_or(LUA_ERRMEM)?;
            super::lgc::fix(l, value.value.gc);
            (*g).tm_names[i] = value;
        }
        Ok(())
    }
}

impl lua_State {
    pub(crate) fn luaT_gettmbyobj(&self, obj: TValue, event: usize) -> Option<TValue> {
        let mt = self.metatable(obj).table()?;
        unsafe {
            let key = (*self.global).tm_names[event];
            (*mt).index_method(event, key)
        }
    }
}
#[inline]
pub(super) unsafe fn by_object(l: *mut lua_State, obj: TValue, event: usize) -> TValue {
    unsafe { (*l).luaT_gettmbyobj(obj, event).unwrap_or(TValue::NIL) }
}

/// Temporaries are rooted above the published top before entering the
/// callee. Caller arguments must be copies, never a borrowed stack window.
pub(crate) unsafe fn luaT_callTM(
    l: *mut lua_State,
    method: TValue,
    args: &[TValue],
    result: bool,
) -> VmResult<TValue> {
    unsafe {
        let ci = (*l).ci;
        let allow = (*ci).is_lua() && (*ci).status & CallInfo::HOOKED == 0;
        let top = (*l).top.ptr;
        let end = (*l).stack_last.ptr.add(super::lstate::EXTRA_STACK);
        if top >= end || args.len() >= end.offset_from_unsigned(top) {
            return Err(LUA_ERRRUN);
        }
        (*top).set(method);
        for (i, &arg) in args.iter().enumerate() {
            (*top.add(1 + i)).set(arg)
        }
        (*l).top.ptr = top.add(1 + args.len());
        ldo::ccall(l, args.len(), i32::from(result), allow)?;
        if !result {
            return Ok(TValue::NIL);
        }
        let slot = (*l).top.ptr.sub(1);
        (*l).top.ptr = slot;
        Ok((*slot).get())
    }
}

// A failed probe only transports the kind of miss. Like lvm.h, never
// carry a reference to the table, slot or metadata through publication.
pub(super) enum Miss {
    NonTable,
    Table,
}

#[inline(always)]
unsafe fn probe(
    obj: TValue,
    get: impl FnOnce(&super::ltable::Table) -> TValue,
) -> Result<TValue, Miss> {
    let table = obj.table().ok_or(Miss::NonTable)?;
    // SAFETY: the live table is read with no allocation or user call.
    let v = get(unsafe { &*table });
    if v.tt == LUA_TNIL {
        Err(Miss::Table)
    } else {
        Ok(v)
    }
}

#[inline]
pub(super) unsafe fn luaV_fastget(obj: TValue, key: TValue) -> Result<TValue, Miss> {
    if let Some(k) = key.as_integer() {
        unsafe { integer(obj, k) }
    } else {
        unsafe { probe(obj, |t| t.luaH_get(key)) }
    }
}

#[inline]
pub(super) unsafe fn field(obj: TValue, key: TValue) -> Result<TValue, Miss> {
    // The loader validates the index, not the constant's dynamic tag.
    if key.tt == (LUA_VSHRSTR | 64) {
        unsafe { probe(obj, |t| t.luaH_getshort(key)) }
    } else {
        unsafe { luaV_fastget(obj, key) }
    }
}

#[inline]
pub(super) unsafe fn integer(obj: TValue, key: i64) -> Result<TValue, Miss> {
    unsafe { probe(obj, |t| t.luaH_getint(key)) }
}

pub(crate) unsafe fn luaV_get(l: *mut lua_State, obj: TValue, key: TValue) -> VmResult<TValue> {
    unsafe {
        match luaV_fastget(obj, key) {
            Ok(v) => Ok(v),
            Err(miss) => luaV_finishget(l, obj, key, miss),
        }
    }
}

// No allocation or reentry may separate the probe from consuming its
// miss. Each delegated object gets its own probe, including the last hop.
#[inline(never)]
pub(super) unsafe fn luaV_finishget(
    l: *mut lua_State,
    mut obj: TValue,
    key: TValue,
    mut miss: Miss,
) -> VmResult<TValue> {
    unsafe {
        for _ in 0..MAXTAGLOOP {
            let tm = match miss {
                Miss::NonTable => {
                    let method = by_object(l, obj, TM_INDEX);
                    if method.tt == LUA_TNIL {
                        return Err(ldebug::type_error(l, obj, b"index"));
                    }
                    method
                }
                Miss::Table => {
                    let t = obj.table().ok_or(LUA_ERRRUN)?;
                    let mt = (*t).metatable;
                    if mt.is_null() {
                        return Ok(TValue::NIL);
                    }
                    let name = (*(*l).global).tm_names[TM_INDEX];
                    let Some(method) = (*mt).index_method(TM_INDEX, name) else {
                        return Ok(TValue::NIL);
                    };
                    method
                }
            };
            if tm.tt & 15 == LUA_TFUNCTION {
                return luaT_callTM(l, tm, &[obj, key], true);
            }
            obj = tm;
            match luaV_fastget(obj, key) {
                Ok(v) => return Ok(v),
                Err(next) => miss = next,
            }
        }
        Err(ldebug::run_error(
            l,
            b"'__index' chain too long; possible loop",
        ))
    }
}

/// Like luaV_fastget, this operation cannot allocate or reenter Lua.
/// An update (including barriers) is complete on success. On a miss
/// no slot or table borrow crosses the publication boundary.
#[inline]
pub(super) unsafe fn luaV_fastset(
    l: *mut lua_State,
    obj: TValue,
    key: TValue,
    value: TValue,
) -> Result<(), Miss> {
    let t = obj.table().ok_or(Miss::NonTable)?;
    // SAFETY: the live table and operands are rooted by the caller.
    // luaH_pset only uses existing storage and performs write barriers.
    unsafe {
        let alloc = (*(*l).global).alloc;
        match (*t).luaH_pset(alloc, key, value) {
            SetResult::Miss => Err(Miss::Table),
            _ => Ok(()),
        }
    }
}

pub(crate) unsafe fn luaV_set(
    l: *mut lua_State,
    obj: TValue,
    key: TValue,
    value: TValue,
) -> VmResult<()> {
    unsafe {
        match luaV_fastset(l, obj, key, value) {
            Ok(()) => Ok(()),
            Err(miss) => luaV_finishset(l, obj, key, value, miss),
        }
    }
}

/// Consume a failed assignment without probing its original target twice.
/// No user code or allocation may intervene between these operations.
#[inline(never)]
pub(super) unsafe fn luaV_finishset(
    l: *mut lua_State,
    mut obj: TValue,
    key: TValue,
    value: TValue,
    mut miss: Miss,
) -> VmResult<()> {
    unsafe {
        for _ in 0..MAXTAGLOOP {
            let tm = by_object(l, obj, TM_NEWINDEX);
            if tm.tt == LUA_TNIL {
                if let Miss::Table = miss {
                    let t = obj.table().ok_or(LUA_ERRRUN)?;
                    return super::lapi::api_raw_put(&mut *l, t, key, value);
                }
                return Err(ldebug::type_error(l, obj, b"index"));
            }
            if tm.tt & 15 == LUA_TFUNCTION {
                luaT_callTM(l, tm, &[obj, key, value], false)?;
                return Ok(());
            }
            obj = tm;
            // As in luaV_finishget, test the last delegated table too.
            miss = match luaV_fastset(l, obj, key, value) {
                Ok(()) => return Ok(()),
                Err(next) => next,
            };
        }
        Err(ldebug::run_error(
            l,
            b"'__newindex' chain too long; possible loop",
        ))
    }
}

pub(crate) unsafe fn luaV_objlen(l: *mut lua_State, obj: TValue) -> VmResult<TValue> {
    unsafe {
        if let Some(s) = obj.string_view() {
            return Ok(TValue::integer(s.len() as i64));
        }
        let tm = by_object(l, obj, TM_LEN);
        if tm.tt != LUA_TNIL {
            return luaT_callTM(l, tm, &[obj, obj], true);
        }
        if let Some(t) = obj.table() {
            return Ok(TValue::integer((*t).luaH_getn((*l).seed()) as i64));
        }
        Err(ldebug::type_error(l, obj, b"get length of"))
    }
}

unsafe fn binary(
    l: *mut lua_State,
    x: TValue,
    y: TValue,
    event: usize,
) -> VmResult<Option<TValue>> {
    unsafe {
        let mut tm = by_object(l, x, event);
        if tm.tt == LUA_TNIL {
            tm = by_object(l, y, event)
        }
        if tm.tt == LUA_TNIL {
            return Ok(None);
        }
        luaT_callTM(l, tm, &[x, y], true).map(Some)
    }
}
pub(crate) unsafe fn luaV_equalobj(l: *mut lua_State, x: TValue, y: TValue) -> VmResult<bool> {
    if x.raw_equal(y) {
        return Ok(true);
    }
    if x.tt != y.tt || !matches!(x.tt & 15, LUA_TTABLE | LUA_TUSERDATA) {
        return Ok(false);
    }
    unsafe { Ok(binary(l, x, y, TM_EQ)?.is_some_and(TValue::truth)) }
}

// Integer vs binary64. Converting the integer to f64 first loses low
// bits for values above 2^53. Compare the integer part, then the sign
// of a fractional remainder. NaN is unordered in both directions.
fn int_float(a: i64, b: f64) -> Option<std::cmp::Ordering> {
    use std::cmp::Ordering::*;
    if b.is_nan() {
        return None;
    }
    if b >= 9223372036854775808.0 {
        return Some(Less);
    }
    if b < -9223372036854775808.0 {
        return Some(Greater);
    }
    let i = b as i64;
    match a.cmp(&i) {
        Equal => (i as f64).partial_cmp(&b),
        other => Some(other),
    }
}

// The outer Option distinguishes a non-numeric pair from an unordered
// numeric comparison. NaN is a completed comparison, never a TM request.
#[inline]
pub(super) fn numeric_order(x: TValue, y: TValue, le: bool) -> Option<bool> {
    use std::cmp::Ordering;
    // SAFETY: only the numeric tags below authorize a union field read.
    unsafe {
        let cmp = match (x.tt, y.tt) {
            (LUA_TNUMBER, LUA_TNUMBER) => Some(x.value.i.cmp(&y.value.i)),
            (LUA_TNUMBER, LUA_VNUMFLT) => int_float(x.value.i, y.value.n),
            (LUA_VNUMFLT, LUA_TNUMBER) => int_float(y.value.i, x.value.n).map(Ordering::reverse),
            (LUA_VNUMFLT, LUA_VNUMFLT) => x.value.n.partial_cmp(&y.value.n),
            _ => return None,
        };
        Some(cmp == Some(Ordering::Less) || le && cmp == Some(Ordering::Equal))
    }
}

#[inline(never)]
pub(super) unsafe fn order_others(
    l: *mut lua_State,
    x: TValue,
    y: TValue,
    le: bool,
) -> VmResult<bool> {
    unsafe {
        if let (Some(a), Some(b)) = (x.string_view(), y.string_view()) {
            let cmp = a.collate(b);
            return Ok(cmp.is_lt() || le && cmp.is_eq());
        }
        let event = if le { TM_LE } else { TM_LT };
        binary(l, x, y, event)?
            .map(TValue::truth)
            .ok_or_else(|| ldebug::order_error(l, x, y))
    }
}

pub(crate) unsafe fn luaV_order(
    l: *mut lua_State,
    x: TValue,
    y: TValue,
    le: bool,
) -> VmResult<bool> {
    match numeric_order(x, y, le) {
        Some(value) => Ok(value),
        None => unsafe { order_others(l, x, y, le) },
    }
}

pub(crate) unsafe fn luaT_trybinTM(
    l: *mut lua_State,
    x: TValue,
    y: TValue,
    event: usize,
) -> VmResult<TValue> {
    unsafe {
        if !(TM_ADD..TM_LT).contains(&event) {
            return Err(LUA_ERRRUN);
        }
        if let Some(v) = binary(l, x, y, event)? {
            return Ok(v);
        }
        let bit = matches!(event, 13..=17 | 19);
        if bit && x.number().is_some() && y.number().is_some() {
            let bad = if super::lobject::tointegerns(x).is_none() {
                x
            } else {
                y
            };
            return Err(ldebug::integer_error(l, bad));
        }
        let bad = if x.number().is_none() { x } else { y };
        Err(ldebug::type_error(
            l,
            bad,
            if bit {
                b"perform bitwise operation on"
            } else {
                b"perform arithmetic on"
            },
        ))
    }
}

unsafe fn stringify(l: *mut lua_State, i: usize) -> VmResult<bool> {
    unsafe {
        let v = (*l).slot(i);
        if v.string().is_some() {
            return Ok(true);
        }
        if v.number().is_none() {
            return Ok(false);
        }
        let mut buf = [0; 64];
        let len = v.luaO_tostringbuff(&mut buf).ok_or(LUA_ERRRUN)?;
        let s = (*l).api_string(&buf[..len]).ok_or(LUA_ERRMEM)?;
        (*l).put(i, s);
        Ok(true)
    }
}

unsafe fn empty(v: TValue) -> bool {
    v.tt == (LUA_VSHRSTR | 64) && unsafe { v.string_view().is_some_and(|s| s.len() == 0) }
}

/// Lua 5.5.1 lvm.c luaV_concat. top remains above both operands for a
/// yielding __concat. luaV_finishOp replaces them only after resumption.
pub(crate) unsafe fn luaV_concat(l: *mut lua_State, mut total: usize) -> VmResult<()> {
    unsafe {
        let floor = (*l).top_index().checked_sub(total).ok_or(LUA_ERRRUN)?;
        if floor < (*l).base_index() {
            return Err(LUA_ERRRUN);
        }
        while total > 1 {
            let top = floor + total;
            let x = (*l).slot(top - 2);
            let convertible = x.string().is_some() || x.number().is_some();
            let mut n = 2;
            if !convertible || !stringify(l, top - 1)? {
                let y = (*l).slot(top - 1);
                let v = binary(l, x, y, TM_CONCAT)?.ok_or_else(|| {
                    ldebug::type_error(l, if convertible { y } else { x }, b"concatenate")
                })?;
                (*l).put(top - 2, v);
            } else if empty((*l).slot(top - 1)) {
                stringify(l, top - 2)?;
            } else if empty(x) {
                let y = (*l).slot(top - 1);
                (*l).put(top - 2, y);
            } else {
                let mut len = (*l).slot(top - 1).string_view().ok_or(LUA_ERRRUN)?.len();
                n = 1;
                while n < total && stringify(l, top - n - 1)? {
                    let part = (*l)
                        .slot(top - n - 1)
                        .string_view()
                        .ok_or(LUA_ERRRUN)?
                        .len();
                    if part >= super::lstring::CONCAT_LIMIT.saturating_sub(len) {
                        (*l).set_top(floor);
                        return Err(ldebug::run_error(l, b"string length overflow"));
                    }
                    len += part;
                    n += 1;
                }
                let joined = (*l).luaS_join(top - n, top, len).ok_or(LUA_ERRMEM)?;
                (*l).put(top - n, joined);
            }
            total -= n - 1;
            (*l).set_top(floor + total);
        }
        Ok(())
    }
}

mod vararg;
pub(super) use vararg::{adjust_varargs, get_vararg, get_varargs};
