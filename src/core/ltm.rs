use super::{
    lfunc::{LClosure, RuntimeProto},
    lstate::lua_State,
    lvm::runtime::{bad, error, memory},
};
use crate::core::string_view;
use crate::defs::lobject::TValue;
use std::ffi::c_int;

pub const PF_VAHID: u8 = 1;
pub const PF_VATAB: u8 = 2;

/// Materialized varargs retain nil holes via their independent 'n' field.
/// Keep the new table on the stack while interning its count field.
/// Neither table nor stack slot addresses survive a recovery attempt.
#[inline(always)]
pub(crate) fn createvarargtab(s: &mut lua_State, first: usize, n: usize) -> Option<TValue> {
    let value = s.create_table::<true>(n, 1)?;
    // Cache hits never allocate. Root the new table before a miss can
    // trigger emergency collection and retry.
    let key = s.cached_string(b"n").or_else(|| {
        s.push(value);
        let key = s.api_string(b"n");
        s.top -= 1;
        key
    })?;
    let t = unsafe { &mut *value.table()? };
    t.init_varargs(s, first, key);
    Some(value)
}

/// Frame setup may collect while creating a named vararg table, or
/// while reporting a stack overflow. Do not borrow a prototype across it.
#[derive(Clone, Copy)]
pub(super) struct FrameLayout {
    pub flags: u8,
    pub params: u8,
    pub slots: u8,
}
impl From<&RuntimeProto> for FrameLayout {
    #[inline]
    fn from(p: &RuntimeProto) -> Self {
        Self {
            flags: p.flags,
            params: p.params,
            slots: p.slots,
        }
    }
}

pub(super) fn luaT_adjustvarargs(
    s: &mut lua_State,
    func: usize,
    p: FrameLayout,
) -> Result<(usize, usize), c_int> {
    let fixed = p.params as usize;
    let slots = p.slots as usize;
    let first = func + 1 + fixed;
    let n = s.top.saturating_sub(first);
    let named = p.flags & PF_VATAB != 0;
    if named && (fixed >= slots || p.flags & PF_VAHID != 0) {
        return Err(bad(s));
    }
    // The suspended caller can inspect the original function and cleared
    // fixed arguments as temporaries, even when the hidden list is empty.
    // A root call with no extras also needs this slot: omitting it changes
    // the observable number of recursive calls before a Lua stack overflow.
    let base = if named { func + 1 } else { first + n + 1 };
    let limit = base + slots;
    let expose = named && s.hooks.calls();
    let top = if expose {
        limit.max(first + n + 1)
    } else {
        limit
    };
    s.check_stack(top.saturating_sub(s.top).max(slots))?;
    s.base = func + 1;
    if named {
        if s.top < first {
            s.set_top(first)
        }
        let table = createvarargtab(s, first, n).ok_or_else(|| memory(s))?;
        if expose {
            // A call hook sees the materialized table atop the original
            // arguments, in addition to its copy in the named slot.
            s.push(table);
        } else {
            s.top = first + 1;
        }
        s.put(first, table);
        s.luaC_checkGC();
    } else {
        // The destination follows all original arguments. Move only
        // supplied fixed parameters and let the frame fill pad the rest.
        let supplied = fixed.min(s.top - (func + 1));
        s.put(base - 1, s.slot(func));
        for i in 0..supplied {
            s.put(base + i, s.slot(func + 1 + i));
        }
        // Clear the caller-visible fixed slots, including missing ones.
        // The hidden extras and the stack top remain untouched.
        s.clear_slots(func + 1, first);
        s.base = base;
        s.top = base + supplied;
    }
    if s.top < limit {
        s.set_top(limit);
    }
    Ok((base, limit))
}

pub fn luaT_getvararg(s: &lua_State, first: usize, n: usize, key: TValue) -> TValue {
    if key.number().is_some()
        && let Some(i) = key.to_integer()
        && i > 0
        && i as usize <= n
    {
        return s.slot(first + i as usize - 1);
    }
    if let Some(p) = key.string()
        && unsafe { string_view(p).as_bytes() == b"n" }
    {
        return TValue::integer(n as i64);
    }
    TValue::NIL
}

pub fn luaT_getvarargs(
    s: &mut lua_State,
    first: usize,
    hidden: usize,
    dest: usize,
    c: usize,
    table: Option<TValue>,
) -> Result<(), c_int> {
    let (tab, n) = if let Some(v) = table {
        let t = v.table().ok_or_else(|| bad(s))?;
        let key = s.luaS_newlstr(b"n").ok_or_else(|| memory(s))?;
        let Some(n) = unsafe { (*t).luaH_get(key) }
            .as_integer()
            .filter(|&v| (0..=i32::MAX as i64 / 2).contains(&v))
        else {
            return Err(error(s, b"vararg table has no proper 'n'"));
        };
        (Some(t), n as usize)
    } else {
        (None, hidden)
    };
    let wanted = if c == 0 { n } else { c - 1 };
    if c == 0 {
        s.check_stack(n)?;
        s.top = dest + n;
    }
    for i in 0..wanted {
        let v = if i >= n {
            TValue::NIL
        } else if let Some(t) = tab {
            unsafe { (*t).luaH_getint(i as i64 + 1) }
        } else {
            s.slot(first + i)
        };
        s.put(dest + i, v)
    }
    Ok(())
}
use super::{ldo::luaD_call, lhooks::Operand};
use crate::ffi::lua::*;

pub const TM_INDEX: usize = 0;
pub const TM_NEWINDEX: usize = 1;
pub const TM_NAMES: [&[u8]; 25] = [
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
pub(super) const MAXTAGLOOP: usize = 2000;
impl lua_State {
    pub fn luaT_init(&mut self) -> Option<()> {
        for (i, name) in TM_NAMES.iter().enumerate() {
            let fixed = self.luaS_newlstr(name)?;
            self.heap.fix_string(fixed);
            self.heap.tm_names[i] = fixed;
        }
        for name in
            std::iter::once(b"_ENV".as_slice()).chain(super::llex::RESERVED_WORDS.iter().copied())
        {
            let fixed = self.luaS_newlstr(name)?;
            self.heap.fix_string(fixed);
            match name {
                b"nil" => self.heap.literal_names[0] = fixed,
                b"false" => self.heap.literal_names[1] = fixed,
                b"true" => self.heap.literal_names[2] = fixed,
                _ => {}
            }
        }
        Some(())
    }
    #[inline]
    pub fn luaT_gettmbyobj(&self, obj: TValue, event: usize) -> Option<TValue> {
        let mt = self.metatable(obj).table()?;
        let v = unsafe { (*mt).luaH_getshort(self.heap.tm_names[event]) };
        (v.tt != LUA_TNIL).then_some(v)
    }
}

// An upvalue accessor with fixed arity and an immediate return cannot
// allocate, suspend, invoke a callback, or expose its frame. Follow the
// general path whenever *entering* it could still change state (growth,
// hooks, suspension or the native recursion limit). No prior instruction
// or side effect may need replay on fallback.
#[inline(always)]
fn accessor(s: &mut lua_State, method: TValue, args: &[TValue], result: bool) -> Option<TValue> {
    use crate::defs::lopcodes::*;
    if cfg!(feature = "plain-dispatch")
        || s.hooks.enabled()
        || s.co.active()
        || s.co.ncalls >= super::ldo::MAX_C_CALLS - 1
        || !s.calls.has_space()
    {
        return None;
    }
    let f = method.lua_closure()?;
    // SAFETY: method is rooted and this fast path does not call Lua.
    let p = unsafe { &*(*f).prototype };
    let captures = unsafe { LClosure::captures(f) };
    if p.flags & (PF_VAHID | PF_VATAB) != 0
        || usize::from(p.params) != args.len()
        || !s.has_space(args.len() + 1 + usize::from(p.slots))
    {
        return None;
    }
    let &[op, ret, ..] = &*p.code else {
        return None;
    };
    if op.a() >= usize::from(p.slots) {
        return None;
    }
    match (op.op(), ret.op(), result) {
        (OP_GETUPVAL, OP_RETURN1, true) if ret.a() == op.a() => s.read_upval(captures.get(op.b())?),
        (OP_SETUPVAL, OP_RETURN0, false) => {
            s.write_upval(captures.get(op.b())?, *args.get(op.a())?)?;
            Some(TValue::NIL)
        }
        _ => None,
    }
}

/// Copy operands above all live registers, then release every borrow of
/// the state. The callback can change the stack, collect, or call back into
/// the VM. On failure the original error object stays at the top.
#[inline(always)]
pub unsafe fn luaT_callTM(
    l: *mut lua_State,
    method: TValue,
    args: &[TValue],
    result: bool,
) -> Result<TValue, c_int> {
    let s = unsafe { &mut *l };
    let start = s.top;
    s.check_stack(args.len() + 1)?;
    s.push(method);
    for &arg in args {
        s.push(arg);
    }
    let status = unsafe { luaD_call(l, args.len() as c_int, c_int::from(result)) };
    if status != LUA_OK {
        return Err(status);
    }
    let s = unsafe { &mut *l };
    s.top = start;
    Ok(if result { s.slot(start) } else { TValue::NIL })
}

#[inline]
fn raw_get(table: *mut super::ltable::Table, key: TValue) -> TValue {
    unsafe {
        if key.tt == (LUA_VSHRSTR | 64) {
            return (*table).luaH_getshort(key);
        }
        match key.as_integer() {
            Some(i) => (*table).luaH_getint(i),
            None => (*table).luaH_get(key),
        }
    }
}
#[cold]
fn index_error(s: &mut lua_State, obj: TValue, direct: bool) -> c_int {
    // A non-table reached through an __index or __newindex chain no longer
    // occupies the operand's register.
    type_error(s, obj, b"index", direct.then_some(Operand::Index))
}

// No allocation or callback. Missing keys on tables with a metatable
// still need the ordinary __index lookup.
#[inline(always)]
pub(super) fn luaV_fastget(obj: TValue, key: TValue) -> Option<TValue> {
    let t = obj.table()?;
    let v = if key.tt == (LUA_VSHRSTR | 64) {
        unsafe { (*t).luaH_getshort(key) }
    } else {
        raw_get(t, key)
    };
    (v.tt != LUA_TNIL || unsafe { !(*t).has_metatable() }).then_some(v)
}

// A constant integer index can skip key normalization and hash
// decoding. A hole with a metatable still needs normal __index lookup.
#[inline(always)]
pub(super) fn luaV_arrayget(obj: TValue, k: i64) -> Option<TValue> {
    // SAFETY: obj is rooted by the executing frame. No callback or
    // reallocation occurs until this read and the metatable test finish.
    let table = unsafe { &*obj.table()? };
    let v = table.array_value(k)?;
    (v.tt != LUA_TNIL || !table.has_metatable()).then_some(v)
}

// Store the hit directly in its destination. A miss leaves that register
// untouched so the VM can retry with the original operands and PC.
#[inline(always)]
pub(super) fn luaV_fastload(s: &mut lua_State, at: usize, obj: TValue, key: TValue) -> Option<()> {
    let value = luaV_fastget(obj, key)?;
    s.put(at, value);
    Some(())
}

#[inline]
pub unsafe fn luaV_get(l: *mut lua_State, obj: TValue, key: TValue) -> Result<TValue, c_int> {
    if let Some(v) = luaV_fastget(obj, key) {
        count_vm!(GetHit);
        return Ok(v);
    }
    unsafe { luaV_getmiss(l, obj, key) }
}
#[inline]
pub(super) unsafe fn luaV_getmiss(
    l: *mut lua_State,
    obj: TValue,
    key: TValue,
) -> Result<TValue, c_int> {
    count_vm!(GetMiss);
    #[cfg(feature = "vm-profile")]
    if obj.string().is_some() {
        count_vm!(StringIndex);
    }
    unsafe { luaV_finishget(l, obj, key) }
}
unsafe fn luaV_finishget(l: *mut lua_State, mut obj: TValue, key: TValue) -> Result<TValue, c_int> {
    for depth in 0..MAXTAGLOOP {
        let t = obj.table();
        let s = unsafe { &mut *l };
        let Some(tm) = s.luaT_gettmbyobj(obj, TM_INDEX) else {
            if t.is_some() {
                return Ok(TValue::NIL);
            }
            return Err(index_error(s, obj, depth == 0));
        };
        if tm.tt & 15 == LUA_TFUNCTION {
            count_vm!(FunctionIndex);
            if let Some(v) = accessor(s, tm, &[obj, key], true) {
                return Ok(v);
            }
            return unsafe { luaT_callTM(l, tm, &[obj, key], true) };
        }
        obj = tm;
        if let Some(t) = obj.table() {
            count_vm!(TableIndex);
            let v = if key.tt == (LUA_VSHRSTR | 64) {
                unsafe { (*t).luaH_getshort(key) }
            } else {
                raw_get(t, key)
            };
            if v.tt != LUA_TNIL {
                return Ok(v);
            }
        }
    }
    Err(error(
        unsafe { &mut *l },
        b"'__index' chain too long; possible loop",
    ))
}

pub(crate) fn raw_put(
    s: &mut lua_State,
    t: *mut super::ltable::Table,
    key: TValue,
    value: TValue,
) -> Result<(), c_int> {
    if key.tt == LUA_TNIL {
        return Err(error(s, b"table index is nil"));
    }
    if key.number().is_some_and(f64::is_nan) {
        return Err(error(s, b"table index is NaN"));
    }
    let ok = unsafe {
        if let Some(i) = key.as_integer() {
            (*t).luaH_setint(s.alloc, i, value)
        } else {
            (*t).luaH_set(s.alloc, key, value)
        }
    };
    if ok.is_none() {
        return Err(memory(s));
    }
    s.heap.barrier(key);
    s.heap.barrier(value);
    Ok(())
}

#[inline]
pub unsafe fn luaV_set(
    l: *mut lua_State,
    obj: TValue,
    key: TValue,
    value: TValue,
) -> Result<(), c_int> {
    unsafe { luaV_set_mode::<false>(l, obj, key, value) }
}

// Host and VM assignments with rooted operands can retry their final
// allocation. Never replay the metamethod lookup or any user callback.
// Internal library initialization may still hold unrooted temporaries.
#[inline]
pub(crate) unsafe fn luaV_set_mode<const RECOVER: bool>(
    l: *mut lua_State,
    obj: TValue,
    key: TValue,
    value: TValue,
) -> Result<(), c_int> {
    if luaV_fastset(unsafe { &mut *l }, obj, key, value) {
        count_vm!(SetHit);
        return Ok(());
    }
    count_vm!(SetMiss);
    unsafe { luaV_finishset::<RECOVER>(l, obj, key, value) }
}

#[inline(always)]
pub(super) fn luaV_arrayset(s: &mut lua_State, obj: TValue, k: i64, value: TValue) -> bool {
    // SAFETY: both operands are rooted and the non-allocating update
    // checks bounds and __newindex before changing the array.
    if let Some(t) = obj.table()
        && unsafe { (*t).update_array(s.alloc, k, value) }
    {
        s.heap.barrier(value);
        return true;
    }
    false
}

// Update existing slots or plain array holes. Failure leaves the table unchanged.
// Both paths preserve the generational and incremental write barriers.
#[inline(always)]
pub(super) fn luaV_fastset(s: &mut lua_State, obj: TValue, key: TValue, value: TValue) -> bool {
    if let Some(k) = key.as_integer() {
        return luaV_arrayset(s, obj, k, value);
    }
    if key.tt == (LUA_VSHRSTR | 64)
        && let Some(t) = obj.table()
    {
        if !unsafe { (*t).update_short(s.alloc, key, value) } {
            if !unsafe { (*t).insert_short_home(s.alloc, key, value) } {
                return false;
            }
            s.heap.barrier(key);
        }
        s.heap.barrier(value);
        return true;
    }
    false
}
unsafe fn luaV_finishset<const RECOVER: bool>(
    l: *mut lua_State,
    mut obj: TValue,
    key: TValue,
    value: TValue,
) -> Result<(), c_int> {
    let put = if RECOVER {
        super::lapi::api_raw_put
    } else {
        raw_put
    };
    for depth in 0..MAXTAGLOOP {
        let s = unsafe { &mut *l };
        let t = obj.table();
        if let Some(t) = t
            // A short key on the original table already missed update_short.
            // Recheck after following a table-valued __newindex.
            && (unsafe { !(*t).has_metatable() }
                || ((depth != 0 || key.tt != (LUA_VSHRSTR | 64)) && raw_get(t, key).tt != LUA_TNIL))
        {
            return put(s, t, key, value);
        }
        let Some(tm) = s.luaT_gettmbyobj(obj, TM_NEWINDEX) else {
            if let Some(t) = t {
                return put(s, t, key, value);
            }
            return Err(index_error(s, obj, depth == 0));
        };
        if tm.tt & 15 == LUA_TFUNCTION {
            if accessor(s, tm, &[obj, key, value], false).is_some() {
                return Ok(());
            }
            unsafe { luaT_callTM(l, tm, &[obj, key, value], false) }?;
            return Ok(());
        }
        obj = tm;
    }
    Err(error(
        unsafe { &mut *l },
        b"'__newindex' chain too long; possible loop",
    ))
}
pub const TM_LEN: usize = 4;
pub const TM_EQ: usize = 5;
pub const TM_ADD: usize = 6;
pub const TM_UNM: usize = 18;
pub const TM_BNOT: usize = 19;
pub const TM_LT: usize = 20;
pub const TM_LE: usize = 21;
pub const TM_CONCAT: usize = 22;
pub const TM_CALL: usize = 23;
pub const TM_CLOSE: usize = 24;

#[inline]
fn method(s: &lua_State, x: TValue, y: TValue, event: usize) -> Option<TValue> {
    s.luaT_gettmbyobj(x, event)
        .or_else(|| s.luaT_gettmbyobj(y, event))
}
/// As in luaT_objtypename, __name applies only to tables and full userdata.
/// A diagnostic is a byte string. A type name can contain non-UTF-8 bytes.
#[cold]
pub(super) fn object_type(s: &mut lua_State, v: TValue) -> Result<Vec<u8>, c_int> {
    if (v.table().is_some() || v.userdata().is_some())
        && let Some(mt) = s.metatable(v).table()
    {
        let key = s.luaS_newlstr(b"__name").ok_or_else(|| memory(s))?;
        if let Some(name) = unsafe { (*mt).luaH_getshort(key) }.string() {
            let name = unsafe { std::ffi::CStr::from_ptr(string_view(name).as_ptr().cast()) };
            return Ok(name.to_bytes().to_vec());
        }
    }
    Ok(super::lapi::type_name((v.tt & 15).into())
        .to_bytes()
        .to_vec())
}

#[cold]
pub(super) fn type_error(
    s: &mut lua_State,
    obj: TValue,
    op: &[u8],
    which: Option<Operand>,
) -> c_int {
    let kind = match object_type(s, obj) {
        Ok(name) => name,
        Err(rc) => return rc,
    };
    let mut msg = [b"attempt to ".as_slice(), op, b" a ", &kind, b" value"].concat();
    if let Some(which) = which {
        s.append_varinfo(&mut msg, which);
    }
    error(s, &msg)
}

#[cold]
pub unsafe fn luaT_trybinTM(
    l: *mut lua_State,
    x: TValue,
    y: TValue,
    event: usize,
) -> Result<TValue, c_int> {
    let s = unsafe { &mut *l };
    if let Some(tm) = method(s, x, y, event) {
        return unsafe { luaT_callTM(l, tm, &[x, y], true) };
    }
    let bit = (13..=17).contains(&event) || event == TM_BNOT;
    if bit && x.number().is_some() && y.number().is_some() {
        let mut msg = b"number".to_vec();
        let which = if x.to_integer().is_none() {
            Operand::Left
        } else {
            Operand::Right
        };
        s.append_varinfo(&mut msg, which);
        msg.extend_from_slice(b" has no integer representation");
        return Err(error(s, &msg));
    }
    let (op, left_ok): (&[u8], bool) = if event == TM_CONCAT {
        (
            b"concatenate",
            matches!(x.tt & 15, LUA_TNUMBER | LUA_TSTRING),
        )
    } else if bit {
        (b"perform bitwise operation on", x.number().is_some())
    } else {
        (b"perform arithmetic on", x.number().is_some())
    };
    let (obj, which) = if left_ok {
        (y, Operand::Right)
    } else {
        (x, Operand::Left)
    };
    Err(type_error(s, obj, op, Some(which)))
}

#[inline]
pub unsafe fn luaV_objlen(l: *mut lua_State, v: TValue) -> Result<TValue, c_int> {
    if let Some(p) = v.string() {
        return Ok(TValue::integer(unsafe { string_view(p).len() as i64 }));
    }
    let s = unsafe { &mut *l };
    if let Some(tm) = s.luaT_gettmbyobj(v, TM_LEN) {
        return unsafe { luaT_callTM(l, tm, &[v, v], true) };
    }
    if let Some(t) = v.table() {
        return Ok(TValue::integer(unsafe { (*t).luaH_getn(s.seed) as i64 }));
    }
    Err(type_error(s, v, b"get length of", Some(Operand::Length)))
}

#[inline]
pub unsafe fn luaV_equalobj(l: *mut lua_State, x: TValue, y: TValue) -> Result<bool, c_int> {
    if x.raw_equal(y) {
        return Ok(true);
    }
    if x.tt == y.tt
        && (x.table().is_some() || x.userdata().is_some())
        && let Some(tm) = method(unsafe { &*l }, x, y, TM_EQ)
    {
        return Ok(unsafe { luaT_callTM(l, tm, &[x, y], true) }?.truth());
    }
    Ok(false)
}

#[inline(always)]
pub unsafe fn luaV_order(l: *mut lua_State, x: TValue, y: TValue, le: bool) -> Result<bool, c_int> {
    if let Some(v) = super::lvm::runtime::order(x, y, le) {
        return Ok(v);
    }
    unsafe { luaV_finishorder(l, x, y, le) }
}

#[inline(never)]
unsafe fn luaV_finishorder(
    l: *mut lua_State,
    x: TValue,
    y: TValue,
    le: bool,
) -> Result<bool, c_int> {
    let event = if le { TM_LE } else { TM_LT };
    let s = unsafe { &mut *l };
    if let Some(tm) = method(s, x, y, event) {
        return Ok(unsafe { luaT_callTM(l, tm, &[x, y], true) }?.truth());
    }
    let a = object_type(s, x)?;
    let b = object_type(s, y)?;
    let msg = if a == b {
        [b"attempt to compare two ".as_slice(), &a, b" values"].concat()
    } else {
        [b"attempt to compare ".as_slice(), &a, b" with ", &b].concat()
    };
    Err(error(s, &msg))
}
