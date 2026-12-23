use super::{
    lfunc::RuntimeProto,
    lstate::lua_State,
    lvm::runtime::{bad, error, memory},
};
use crate::core::string_view;
use crate::defs::lobject::TValue;
use std::ffi::c_int;

pub const PF_VAHID: u8 = 1;
pub const PF_VATAB: u8 = 2;

// Lua 5.5.1 ltm.c createvarargtab. The new table is rooted before
// resizing or interning "n". Preserve nil holes and the original order.
fn createvarargtab(s: &mut lua_State, first: usize, n: usize) -> Result<(), c_int> {
    s.push_table(n, 1).ok_or_else(|| memory(s))?;
    let key = s.api_string(b"n").ok_or_else(|| memory(s))?;
    let t = s.slot(s.top - 1).table().ok_or_else(|| bad(s))?;
    raw_put(s, t, key, TValue::integer(n as i64))?;
    for i in 0..n {
        raw_put(s, t, TValue::integer(i as i64 + 1), s.slot(first + i))?;
    }
    s.luaC_checkGC();
    Ok(())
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
    let n = s.top.checked_sub(first).ok_or_else(|| bad(s))?;
    if fixed >= slots {
        return Err(bad(s));
    }
    let base = if p.flags & PF_VATAB != 0 {
        if p.flags & PF_VAHID != 0 {
            return Err(bad(s));
        }
        createvarargtab(s, first, n)?;
        s.put(first, s.slot(s.top - 1));
        func + 1
    } else {
        // buildhiddenargs in ltm.c. The real function slot is kept in
        // ci.func so a tail call can always move back to that slot.
        s.check_stack(slots + 1)?;
        s.push(s.slot(func));
        let base = s.top;
        for j in 0..fixed {
            s.push(s.slot(func + 1 + j));
            s.put(func + 1 + j, TValue::NIL);
        }
        s.put(s.top, TValue::NIL);
        base
    };
    s.base = base;
    Ok((base, base + slots))
}

pub fn luaT_getvararg(s: &lua_State, first: usize, n: usize, key: TValue) -> TValue {
    if key.number().is_some()
        && let Some(i) = key.to_integer()
        && i > 0
        && i <= n as i64
    {
        return s.slot(first + i as usize - 1);
    }
    // SAFETY: the key comes from a live register. No GC or callback
    // occurs during this byte comparison.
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
        let key = s.api_string(b"n").ok_or_else(|| memory(s))?;
        let t = v.table().ok_or_else(|| bad(s))?;
        // SAFETY: the table is rooted in the published register window.
        // "n" is interned and the short lookup cannot reenter the VM.
        let Some(n) = unsafe { (*t).luaH_getshort(key) }
            .as_integer()
            .filter(|&v| (0..=i32::MAX as i64 / 2).contains(&v))
        else {
            return Err(error(s, b"vararg table has no proper 'n'"));
        };
        (Some(v), n as usize)
    } else {
        (None, hidden)
    };
    let wanted = if c == 0 { n } else { c - 1 };
    if c == 0 {
        s.check_stack(n)?;
        s.top = dest + n;
    }
    let used = n.min(wanted);
    if let Some(v) = tab {
        let t = v.table().ok_or_else(|| bad(s))?;
        for i in 0..used {
            // SAFETY: growth has completed. Neither the table read nor the
            // slot write can trigger collection or invalidate this table.
            s.put(dest + i, unsafe { (*t).luaH_getint(i as i64 + 1) });
        }
    } else {
        for i in 0..used {
            s.put(dest + i, s.slot(first + i));
        }
    }
    s.clear_slots(dest + used, dest + wanted);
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
    // fasttm is used only on tables. Other types consult their global
    // metatable directly and do not populate a table's absence bits.
    fn index_tm(&self, obj: TValue, event: usize) -> Option<TValue> {
        if obj.table().is_none() {
            return self.luaT_gettmbyobj(obj, event);
        }
        let mt = self.metatable(obj).table()?;
        // SAFETY: mt is attached to the current target. This probe neither
        // allocates nor calls Lua. Only the copied result escapes.
        unsafe { (*mt).index_method(event, self.heap.tm_names[event]) }
    }

    #[inline]
    pub fn luaT_gettmbyobj(&self, obj: TValue, event: usize) -> Option<TValue> {
        let mt = self.metatable(obj).table()?;
        let v = unsafe { (*mt).luaH_getshort(self.heap.tm_names[event]) };
        (v.tt != LUA_TNIL).then_some(v)
    }
}

/// Copy operands above all live registers, then release every borrow of
/// the state. The callback can change the stack, collect, or call back into
/// the VM. On failure the original error object stays at the top.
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

// luaV_fastget returns a miss for nil even without a metatable. The
// caller publishes PC and top before entering the finish routine.
pub(super) fn luaV_fastget(obj: TValue, key: TValue) -> Option<TValue> {
    let v = raw_get(obj.table()?, key);
    (v.tt != LUA_TNIL).then_some(v)
}

#[inline]
#[cfg(any(feature = "c-api", feature = "rust-api"))]
pub unsafe fn luaV_get(l: *mut lua_State, obj: TValue, key: TValue) -> Result<TValue, c_int> {
    if let Some(v) = luaV_fastget(obj, key) {
        count_vm!(GetHit);
        return Ok(v);
    }
    // SAFETY: the caller roots the object and key across any method.
    unsafe { luaV_finishget(l, obj, key) }
}
pub(super) unsafe fn luaV_finishget(
    l: *mut lua_State,
    mut obj: TValue,
    key: TValue,
) -> Result<TValue, c_int> {
    count_vm!(GetMiss);
    #[cfg(feature = "vm-profile")]
    if obj.string().is_some() {
        count_vm!(StringIndex);
    }
    for depth in 0..MAXTAGLOOP {
        let t = obj.table();
        let s = unsafe { &mut *l };
        let Some(tm) = s.index_tm(obj, TM_INDEX) else {
            if t.is_some() {
                return Ok(TValue::NIL);
            }
            return Err(index_error(s, obj, depth == 0));
        };
        if tm.tt & 15 == LUA_TFUNCTION {
            count_vm!(FunctionIndex);
            return unsafe { luaT_callTM(l, tm, &[obj, key], true) };
        }
        obj = tm;
        if obj.table().is_some() {
            count_vm!(TableIndex);
        }
        if let Some(v) = luaV_fastget(obj, key) {
            return Ok(v);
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
#[cfg(any(feature = "c-api", feature = "rust-api"))]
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
#[cfg(any(feature = "c-api", feature = "rust-api"))]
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
    // SAFETY: the caller preserves the operands and retry contract.
    unsafe { luaV_finishset::<RECOVER>(l, obj, key, value) }
}

// lvm.h luaV_fastset and luaV_finishfastset. No allocation or callback.
// Only a new short-key insertion can add a key edge in this step.
pub(super) fn luaV_fastset(s: &mut lua_State, obj: TValue, key: TValue, value: TValue) -> bool {
    use super::ltable::SetResult;
    let Some(t) = obj.table() else { return false };
    // SAFETY: the live target has exclusive access during this probe.
    // A miss does not modify any slot. Release the borrow before marking.
    match unsafe { (*t).luaH_pset(s.alloc, key, value) } {
        SetResult::Miss => return false,
        SetResult::Inserted => s.heap.barrier(key),
        SetResult::Updated => {}
    }
    s.heap.barrier(value);
    true
}

pub(super) unsafe fn luaV_finishset<const RECOVER: bool>(
    l: *mut lua_State,
    mut obj: TValue,
    key: TValue,
    value: TValue,
) -> Result<(), c_int> {
    count_vm!(SetMiss);
    let put = if RECOVER {
        super::lapi::api_raw_put
    } else {
        raw_put
    };
    for depth in 0..MAXTAGLOOP {
        let s = unsafe { &mut *l };
        let t = obj.table();
        let Some(tm) = s.index_tm(obj, TM_NEWINDEX) else {
            if let Some(t) = t {
                // api_set anchors the forwarded target, key and value before
                // any retry. A weak metatable may be its only other owner.
                return put(s, t, key, value);
            }
            return Err(index_error(s, obj, depth == 0));
        };
        if tm.tt & 15 == LUA_TFUNCTION {
            // SAFETY: the method and arguments are copied to the active
            // stack before entry. Never replay a callback after a yield.
            unsafe { luaT_callTM(l, tm, &[obj, key, value], false) }?;
            return Ok(());
        }
        obj = tm;
        // lvm.c luaV_finishset probes the next table in THIS iteration.
        // The loop bound counts metamethod lookups, not raw writes.
        if luaV_fastset(s, obj, key, value) {
            return Ok(());
        }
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

#[cfg(any(feature = "c-api", feature = "rust-api"))]
pub unsafe fn luaV_order(l: *mut lua_State, x: TValue, y: TValue, le: bool) -> Result<bool, c_int> {
    if let Some(v) = super::lvm::runtime::numeric_order(x, y, le) {
        return Ok(v);
    }
    unsafe { luaV_finishorder(l, x, y, le) }
}

pub(super) unsafe fn luaV_finishorder(
    l: *mut lua_State,
    x: TValue,
    y: TValue,
    le: bool,
) -> Result<bool, c_int> {
    if let (Some(a), Some(b)) = (x.string(), y.string()) {
        // SAFETY: both strings are rooted and collation cannot reenter Lua.
        let cmp = unsafe { string_view(a).collate(string_view(b)) };
        return Ok(if le { cmp.is_le() } else { cmp.is_lt() });
    }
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
