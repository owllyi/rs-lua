//! Lua-facing debug functions. All potentially throwing callbacks are
//! registered through src/c_api/shim/debug.inc. Rust propagates errors as statuses.
use super::{
    lauxmeta::tolstring,
    lcheck::{self, Text},
    traceback as trace,
};
use crate::core::{MAXSHORTLEN, string_view};
use crate::{
    core::{
        lapi::api_raw_put,
        ldo::{luaD_callnoyield, luaD_pcall},
        lhooks::*,
        lstate::lua_State,
        luserdata::{get_user_value, set_user_value},
        lvm::runtime::{error, memory},
        upvalue as captures,
    },
    defs::lobject::{TValue, Value},
    ffi::lua::*,
};
use std::{
    ffi::{CStr, c_char, c_int, c_void},
    ptr,
};

type Results = Result<c_int, c_int>;

macro_rules! debug_functions {
    ($($name:ident),+ $(,)?) => {
        mod guarded {
            #[cfg(feature = "c-api")]
            use super::*;
            #[cfg(not(feature = "c-api"))]
            pub(crate) use super::callbacks::{$($name),+};
            #[cfg(feature = "c-api")]
            #[allow(improper_ctypes, reason = "lua_State is opaque to the C wrappers")]
            unsafe extern "C" {
                $(
                    #[link_name = concat!("rs_wrap_db_", stringify!($name))]
                    pub(super) fn $name(l: *mut lua_State) -> c_int;
                )+
            }
        }
        const FUNCTIONS: &[(&[u8],lua_CFunction)] = &[
            (b"debug",rs_wrap_db_debug),
            $((stringify!($name).as_bytes(),guarded::$name)),+
        ];
        mod callbacks {
            use super::*;
            $(
                #[cfg_attr(any(feature = "c-api",not(feature = "rust-api")),unsafe(export_name = concat!("rs_db_", stringify!($name))))]
                pub(crate) unsafe extern "C" fn $name(l: *mut lua_State) -> c_int {
                    super::$name(unsafe { &mut *l }).unwrap_or_else(|rc| -rc)
                }
            )+
        }
    }
}

debug_functions!(
    getregistry,
    getmetatable,
    setmetatable,
    getuservalue,
    setuservalue,
    getinfo,
    getlocal,
    setlocal,
    getupvalue,
    setupvalue,
    upvalueid,
    upvaluejoin,
    gethook,
    sethook,
    traceback,
);

fn set(s: &mut lua_State, table: TValue, key: TValue, value: TValue) -> Option<()> {
    unsafe { (*table.table()?).luaH_set(s.allocator(), key, value)? };
    Some(())
}

// Keep an unpublished debug value alive while its key is interned.
// api_raw_put roots all three operands before retrying a failed resize.
fn field(s: &mut lua_State, table: TValue, key: &[u8], value: TValue) -> Option<()> {
    s.push(value);
    let name = s.api_string(key);
    s.pop_slots(1);
    api_raw_put(s, table.table()?, name?, value).ok()
}

fn string_field(s: &mut lua_State, table: TValue, key: &[u8], bytes: &[u8]) -> Option<()> {
    let value = s.api_string(bytes)?;
    field(s, table, key, value)
}

fn open(s: &mut lua_State) -> Option<()> {
    let lib = s.create_table::<true>(0, FUNCTIONS.len())?;
    s.push(lib);
    for &(name, f) in FUNCTIONS {
        let value = s.luaF_newCclosure(f, 0)?;
        let key = s.api_string(name)?;
        set(s, lib, key, value)?;
    }
    s.luaC_checkGC();
    Some(())
}

#[cfg_attr(feature = "c-api", unsafe(no_mangle))]
pub(super) unsafe extern "C" fn rs_db_open(l: *mut lua_State) -> c_int {
    let s = unsafe { &mut *l };
    if open(s).is_some() { 1 } else { -memory(s) }
}

#[cold]
fn type_error(s: &mut lua_State, arg: c_int, expected: &[u8]) -> c_int {
    lcheck::wrong_type(s, arg, expected)
}

#[cold]
fn argument_error(s: &mut lua_State, arg: c_int, reason: &[u8]) -> c_int {
    lcheck::argument(s, arg, reason)
}

fn any(s: &mut lua_State, arg: c_int) -> Result<TValue, c_int> {
    s.stack_value(arg)
        .ok_or_else(|| argument_error(s, arg, b"value expected"))
}

fn function(s: &mut lua_State, arg: c_int) -> Result<TValue, c_int> {
    s.stack_value(arg)
        .filter(|v| v.tt & 15 == LUA_TFUNCTION)
        .ok_or_else(|| type_error(s, arg, b"function"))
}

fn integer(s: &mut lua_State, arg: c_int) -> Result<c_int, c_int> {
    let v = s.stack_value(arg).unwrap_or(TValue::NIL);
    if let Some(n) = v.to_integer() {
        Ok(n as c_int)
    } else if v.numeric().is_some() {
        Err(argument_error(
            s,
            arg,
            b"number has no integer representation",
        ))
    } else {
        Err(type_error(s, arg, b"number"))
    }
}

fn optional_integer(s: &mut lua_State, arg: c_int, default: c_int) -> Result<c_int, c_int> {
    if s.stack_value(arg).is_none_or(|v| v.tt == LUA_TNIL) {
        Ok(default)
    } else {
        integer(s, arg)
    }
}

// Numeric arguments are converted in place, keeping the string rooted.
fn string(s: &mut lua_State, arg: c_int) -> Result<TValue, c_int> {
    let mut value = s.stack_value(arg).unwrap_or(TValue::NIL);
    let mut buf = [0u8; 64];
    if let Some(n) = value.luaO_tostringbuff(&mut buf) {
        value = s.api_string(&buf[..n]).ok_or_else(|| memory(s))?;
        s.put(s.base_index() + arg as usize - 1, value);
    }
    if value.string().is_some() {
        Ok(value)
    } else {
        Err(type_error(s, arg, b"string"))
    }
}

fn c_bytes(v: &TValue) -> &[u8] {
    let st = v.string().unwrap();
    unsafe { CStr::from_ptr(string_view(st).as_ptr().cast()) }.to_bytes()
}

fn push_name(s: &mut lua_State, name: *const c_char) -> Results {
    let value = if name.is_null() {
        TValue::NIL
    } else {
        // Local and upvalue names belong to the rooted frame/function
        // or to static storage for temporary slots.
        s.api_string(unsafe { CStr::from_ptr(name) }.to_bytes())
            .ok_or_else(|| memory(s))?
    };
    s.push(value);
    Ok(1)
}

/// An optional first argument selects another thread. Its argument slot
/// keeps the thread live throughout the operation. The current thread is
/// always reborrowed from the caller, even if passed explicitly.
#[derive(Clone, Copy)]
struct Target {
    other: Option<*mut lua_State>,
    arg: c_int,
}

impl Target {
    fn new(s: &lua_State) -> Self {
        let thread = s.stack_value(1).and_then(TValue::as_thread);
        Self {
            other: thread.filter(|&t| !ptr::eq(t, s)),
            arg: 1 + c_int::from(thread.is_some()),
        }
    }
    fn get(self, s: &mut lua_State) -> &mut lua_State {
        match self.other {
            Some(t) => unsafe { &mut *t },
            None => s,
        }
    }
    // Operations on another thread may enter emergency GC. Reborrow
    // this caller at the actual handoff, after any intervening mutations.
    fn with<R>(self, s: &mut lua_State, run: impl FnOnce(&mut lua_State) -> R) -> R {
        let Some(t) = self.other else { return run(s) };
        // SAFETY: rooted_debug keeps t alive. No caller access spans run,
        // and the result type cannot borrow the temporary target.
        unsafe { crate::core::active::scope(s, &[], || run(&mut *t)) }
    }
    fn check(self, s: &mut lua_State, extra: usize) -> Result<(), c_int> {
        if self.other.is_some() && !self.with(s, |source| source.api_reserve(extra)) {
            Err(error(s, b"stack overflow"))
        } else {
            Ok(())
        }
    }
    fn frame(self, s: &mut lua_State, level: c_int) -> Result<lua_Debug, c_int> {
        lua_Debug::at(self.get(s), level)
            .ok_or_else(|| argument_error(s, self.arg, b"level out of range"))
    }
}

fn getregistry(s: &mut lua_State) -> Results {
    s.push(s.registry());
    Ok(1)
}

fn getmetatable(s: &mut lua_State) -> Results {
    let object = any(s, 1)?;
    s.push(s.metatable(object));
    Ok(1)
}

fn setmetatable(s: &mut lua_State) -> Results {
    let mt = s
        .stack_value(2)
        .filter(|v| v.tt == LUA_TNIL || v.table().is_some())
        .ok_or_else(|| type_error(s, 2, b"nil or table"))?;
    let object = s.slot(s.base_index());
    s.set_metatable(object, mt);
    s.set_top(s.base_index() + 1);
    Ok(1)
}

fn getuservalue(s: &mut lua_State) -> Results {
    let index = optional_integer(s, 2, 1)?;
    if s.stack_value(1).is_none_or(|v| v.tt & 15 != LUA_TUSERDATA) {
        s.push(TValue::NIL);
    } else if get_user_value(s, 1, index) != LUA_TNONE {
        // Distinguish an existing slot containing nil from a missing one.
        s.push(TValue::boolean(true));
        return Ok(2);
    }
    Ok(1)
}

fn setuservalue(s: &mut lua_State) -> Results {
    let index = optional_integer(s, 3, 1)?;
    if s.stack_value(1).is_none_or(|v| v.tt & 15 != LUA_TUSERDATA) {
        return Err(type_error(s, 1, b"userdata"));
    }
    any(s, 2)?;
    s.set_top(s.base_index() + 2);
    if set_user_value(s, 1, index) == 0 {
        s.push(TValue::NIL);
    }
    Ok(1)
}

fn info_table(
    s: &mut lua_State,
    options: &[u8],
    ar: &lua_Debug,
    func: Option<TValue>,
    lines: Option<TValue>,
) -> Option<()> {
    // Use Lua's insertion and growth order. A host allocator can observe
    // both the intermediate sizes and the retry at each growth boundary.
    let table = s.create_table::<true>(0, 0)?;
    s.push(table);
    if options.contains(&b'S') {
        let source = unsafe { std::slice::from_raw_parts(ar.source.cast(), ar.srclen) };
        string_field(s, table, b"source", source)?;
        string_field(
            s,
            table,
            b"short_src",
            CStr::from_bytes_until_nul(&ar.short_src).ok()?.to_bytes(),
        )?;
        field(
            s,
            table,
            b"linedefined",
            TValue::integer(ar.linedefined.into()),
        )?;
        field(
            s,
            table,
            b"lastlinedefined",
            TValue::integer(ar.lastlinedefined.into()),
        )?;
        string_field(
            s,
            table,
            b"what",
            unsafe { CStr::from_ptr(ar.what) }.to_bytes(),
        )?;
    }
    if options.contains(&b'l') {
        field(
            s,
            table,
            b"currentline",
            TValue::integer(ar.currentline.into()),
        )?;
    }
    if options.contains(&b'u') {
        field(s, table, b"nups", TValue::integer(ar.nups.into()))?;
        field(s, table, b"nparams", TValue::integer(ar.nparams.into()))?;
        field(s, table, b"isvararg", TValue::boolean(ar.isvararg != 0))?;
    }
    if options.contains(&b'n') {
        if !ar.name.is_null() {
            string_field(
                s,
                table,
                b"name",
                unsafe { CStr::from_ptr(ar.name) }.to_bytes(),
            )?;
        } else {
            field(s, table, b"name", TValue::NIL)?;
        }
        string_field(
            s,
            table,
            b"namewhat",
            unsafe { CStr::from_ptr(ar.namewhat) }.to_bytes(),
        )?;
    }
    if options.contains(&b'r') {
        field(s, table, b"ftransfer", TValue::integer(ar.ftransfer.into()))?;
        field(s, table, b"ntransfer", TValue::integer(ar.ntransfer.into()))?;
    }
    if options.contains(&b't') {
        field(s, table, b"istailcall", TValue::boolean(ar.istailcall != 0))?;
        field(s, table, b"extraargs", TValue::integer(ar.extraargs.into()))?;
    }
    if let Some(v) = lines {
        field(s, table, b"activelines", v)?;
    }
    if let Some(v) = func {
        field(s, table, b"func", v)?;
    }
    s.luaC_checkGC();
    Some(())
}

// A finalizer can overwrite an ancestor's argument slots via debug.setlocal.
// Keep independent copies of the target and options for this operation.
fn rooted_debug(s: &mut lua_State, run: fn(&mut lua_State) -> Results) -> Results {
    let roots: [TValue; 4] =
        std::array::from_fn(|i| s.stack_value(i as c_int + 1).unwrap_or(TValue::NIL));
    let l = ptr::from_mut(s);
    // SAFETY: only run accesses this state until the synchronous return.
    unsafe { crate::core::active::scope(l, &roots, || run(&mut *l)) }
}

fn getinfo(s: &mut lua_State) -> Results {
    rooted_debug(s, getinfo_inner)
}

fn getinfo_inner(s: &mut lua_State) -> Results {
    let target = Target::new(s);
    let arg = target.arg;
    let option = if s.stack_value(arg + 1).is_none_or(|v| v.tt == LUA_TNIL) {
        None
    } else {
        Some(string(s, arg + 1)?)
    };
    let requested = option.as_ref().map_or(&b"flnSrtu"[..], c_bytes);
    target.check(s, 3)?;
    if requested.first() == Some(&b'>') {
        return Err(argument_error(s, arg + 1, b"invalid option '>'"));
    }
    let by_function = s
        .stack_value(arg)
        .is_some_and(|v| v.tt & 15 == LUA_TFUNCTION);
    let ar = if by_function {
        lua_Debug::blank()
    } else {
        let level = integer(s, arg)?;
        let Some(ar) = lua_Debug::at(target.get(s), level) else {
            s.push(TValue::NIL);
            return Ok(1);
        };
        ar
    };
    // Options are idempotent. Deduplicating bounds scratch space even for
    // a very long option string, leaving room for '>' and a trailing NUL.
    let mut options = [0u8; 10];
    let mut len = usize::from(by_function);
    if len != 0 {
        options[0] = b'>';
    }
    let mut valid = true;
    for &ch in requested {
        if !b"SlunrtfL".contains(&ch) {
            valid = false;
            continue;
        }
        if !options[..len].contains(&ch) {
            options[len] = ch;
            len += 1;
        }
    }
    let what = CStr::from_bytes_with_nul(&options[..=len]).unwrap();
    // The function form always pushes the original option string with a
    // leading '>'. Hooks, error handlers and the allocator can observe it.
    if by_function {
        if requested.len() < MAXSHORTLEN {
            if !s.api_reserve(1) {
                return Err(lcheck::fail_memory(s));
            }
            let mut buf = [0; MAXSHORTLEN];
            buf[0] = b'>';
            buf[1..1 + requested.len()].copy_from_slice(requested);
            let key = s
                .api_string(&buf[..1 + requested.len()])
                .ok_or_else(|| lcheck::fail_memory(s))?;
            crate::core::lapi::push_string_result(s, key);
        } else {
            let mut text = Text::new(s);
            text.add(b">");
            text.add(requested);
            if text.push(s).is_null() {
                return Err(lcheck::fail_memory(s));
            }
        }
    }
    // Materializing the option string may have run finalizers.
    target.check(s, 3)?;
    // db_getinfo reads the argument again after lua_pushfstring. Its
    // replacement may not be in rooted_debug's original snapshot.
    let func = if by_function {
        let Some(f) = s.stack_value(arg).filter(|v| v.tt & 15 == LUA_TFUNCTION) else {
            return Err(argument_error(s, arg, b"function expected"));
        };
        Some(f)
    } else {
        None
    };
    let l = ptr::from_mut(s);
    // SAFETY: protect the new closure (including source and name strings)
    // until the result is published, even if another callback mutates arg.
    // The outer borrow is suspended until the synchronous scope returns.
    unsafe {
        crate::core::active::scope(l, func.as_slice(), || {
            collect_info(&mut *l, target, func, ar, what, valid)
        })
    }
}

fn collect_info(
    s: &mut lua_State,
    target: Target,
    func: Option<TValue>,
    mut ar: lua_Debug,
    what: &CStr,
    valid: bool,
) -> Results {
    let arg = target.arg;
    let options = what.to_bytes();
    let result = target.with(s, |source| {
        let top = source.top_index();
        if let Some(f) = func {
            source.push(f);
        }
        if let Err(status) = ar.info(source, what) {
            let object = source.slot(source.top_index() - 1);
            source.set_top(top);
            return Err((status, object));
        }
        // Leave f and L on the selected stack for invalid-option handlers.
        if !valid {
            return Ok(None);
        }
        let function = options.contains(&b'f').then(|| source.slot(top));
        let lines = options
            .contains(&b'L')
            .then(|| source.slot(top + usize::from(function.is_some())));
        source.set_top(top);
        Ok(Some((function, lines)))
    });
    let (function, lines) = match result {
        Ok(Some(values)) => values,
        Ok(None) => return Err(argument_error(s, arg + 1, b"invalid option")),
        Err((status, object)) => {
            s.push(object);
            return Err(status);
        }
    };
    // Keep both optional results rooted on the caller, including when
    // inspecting another thread. The frame or function argument owns the
    // debug strings. Each allocation retries without rebuilding the table.
    let base = s.top_index();
    for value in [function, lines].into_iter().flatten() {
        s.push(value);
    }
    if info_table(s, options, &ar, function, lines).is_none() {
        s.set_top(base);
        return Err(memory(s));
    }
    let table = s.slot(s.top_index() - 1);
    s.set_top(base);
    s.push(table);
    Ok(1)
}

// Keep the value on the caller stack while allocating its name.
fn named_value(s: &mut lua_State, name: *const c_char) -> Results {
    push_name(s, name)?;
    let value = s.slot(s.top_index() - 2);
    s.put(s.top_index() - 2, s.slot(s.top_index() - 1));
    s.put(s.top_index() - 1, value);
    Ok(2)
}

fn getlocal(s: &mut lua_State) -> Results {
    rooted_debug(s, getlocal_inner)
}

fn getlocal_inner(s: &mut lua_State) -> Results {
    let target = Target::new(s);
    let n = integer(s, target.arg + 1)?;
    if let Some(f) = s
        .stack_value(target.arg)
        .filter(|v| v.tt & 15 == LUA_TFUNCTION)
    {
        s.push(f);
        let name = unsafe { get_local(s, ptr::null(), n) };
        return push_name(s, name);
    }
    let level = integer(s, target.arg)?;
    let ar = target.frame(s, level)?;
    target.check(s, 1)?;
    let source = target.get(s);
    let name = unsafe { get_local(source, &ar, n) };
    if name.is_null() {
        s.push(TValue::NIL);
        return Ok(1);
    }
    let v = source.slot(source.top_index() - 1);
    source.pop_slots(1);
    s.push(v);
    named_value(s, name)
}

fn setlocal(s: &mut lua_State) -> Results {
    rooted_debug(s, setlocal_inner)
}

fn setlocal_inner(s: &mut lua_State) -> Results {
    let target = Target::new(s);
    let level = integer(s, target.arg)?;
    let n = integer(s, target.arg + 1)?;
    let ar = target.frame(s, level)?;
    let v = any(s, target.arg + 2)?;
    // Keep exactly the argument slots preceding the replacement value.
    s.set_top(s.base_index() + target.arg as usize + 1);
    target.check(s, 1)?;
    let dest = target.get(s);
    let top = dest.top_index();
    dest.push(v);
    let name = unsafe { set_local(dest, &ar, n) };
    dest.set_top(top);
    push_name(s, name)
}

fn upvalue(s: &mut lua_State, get: bool) -> Results {
    let n = integer(s, 2)?;
    function(s, 1)?;
    let name = if get {
        captures::get(s, 1, n)
    } else {
        captures::set(s, 1, n)
    };
    if name.is_null() {
        return Ok(0);
    }
    if get {
        named_value(s, name)
    } else {
        push_name(s, name)
    }
}

fn getupvalue(s: &mut lua_State) -> Results {
    upvalue(s, true)
}
fn setupvalue(s: &mut lua_State) -> Results {
    any(s, 3)?;
    upvalue(s, false)
}

fn upvalueid(s: &mut lua_State) -> Results {
    let n = integer(s, 2)?;
    function(s, 1)?;
    let id = captures::id(s, 1, n);
    s.push(if id.is_null() {
        TValue::NIL
    } else {
        TValue {
            tt: LUA_TLIGHTUSERDATA,
            value: Value { p: id },
        }
    });
    Ok(1)
}

fn join_arg(s: &mut lua_State, arg: c_int) -> Result<(TValue, c_int), c_int> {
    let n = integer(s, arg + 1)?;
    let f = function(s, arg)?;
    if captures::id(s, arg, n).is_null() {
        Err(argument_error(s, arg + 1, b"invalid upvalue index"))
    } else {
        Ok((f, n))
    }
}

fn upvaluejoin(s: &mut lua_State) -> Results {
    let (f, i) = join_arg(s, 1)?;
    let (g, j) = join_arg(s, 3)?;
    if f.lua_closure().is_none() {
        return Err(argument_error(s, 1, b"Lua function expected"));
    }
    if g.lua_closure().is_none() {
        return Err(argument_error(s, 3, b"Lua function expected"));
    }
    captures::join(s, 1, i, 3, j);
    Ok(0)
}

#[cfg(not(feature = "c-api"))]
const DEBUG_HOOK: Hook = rs_db_hook;
#[cfg(feature = "c-api")]
unsafe extern "C" {
    static rs_debug_hook: Hook;
}

const MASKS: [(u8, u8); 3] = [(b'c', MASKCALL), (b'r', MASKRET), (b'l', MASKLINE)];

fn hook_table(s: &mut lua_State, create: bool) -> Option<TValue> {
    const KEY: &[u8] = b"_HOOKKEY";
    let registry = s.registry().table()?;
    let key = s.api_string(KEY)?;
    // SAFETY: the registry is a permanent root. No allocation during lookup.
    let current = unsafe { (*registry).luaH_get(key) };
    if current.table().is_some() || !create {
        return Some(current);
    }
    let table = s.luaH_new(0, 2)?;
    // hook_table retries as a unit. No collection may separate this
    // private table from its first write and publication in the registry.
    let mode = s.luaS_newlstr(b"k")?;
    let name = s.luaS_newlstr(b"__mode")?;
    set(s, table, name, mode)?;
    s.set_metatable(table, table);
    set(s, s.registry(), key, table)?;
    Some(table)
}

fn hook_lookup(s: &mut lua_State, key: TValue) -> Option<(TValue, TValue)> {
    let table = hook_table(s, false)?;
    // SAFETY: no callback or allocation can change the registry here.
    let value = table
        .table()
        .map_or(TValue::NIL, |p| unsafe { (*p).luaH_get(key) });
    Some((table, value))
}

fn sethook(s: &mut lua_State) -> Results {
    rooted_debug(s, sethook_inner)
}

fn sethook_inner(s: &mut lua_State) -> Results {
    let target = Target::new(s);
    let arg = target.arg;
    let (hook, mask, count, value) = if s.stack_value(arg).is_none_or(|v| v.tt == LUA_TNIL) {
        s.set_top(s.base_index() + arg as usize);
        (None, 0, 0, TValue::NIL)
    } else {
        let pattern = string(s, arg + 1)?;
        let value = function(s, arg)?;
        let count = optional_integer(s, arg + 2, 0)?;
        let mut mask = if count > 0 { MASKCOUNT } else { 0 };
        for (ch, bit) in MASKS {
            if c_bytes(&pattern).contains(&ch) {
                mask |= bit
            }
        }
        (Some(debug_hook()), mask, count, value)
    };
    let key = target.get(s).identity();
    // A failed build has not installed the hook. Discard its private
    // table and rebuild before changing the target thread's hook mask.
    let table = s
        .try_alloc(|s| hook_table(s, true))
        .ok_or_else(|| memory(s))?;
    target.check(s, 1)?;
    s.try_alloc(|s| set(s, table, key, value))
        .ok_or_else(|| memory(s))?;
    s.push(table); // C temporary still visible to a return hook.
    install_hook(target.get(s), hook, mask.into(), count);
    Ok(0)
}

fn gethook(s: &mut lua_State) -> Results {
    if s.top_index() == s.base_index() && current_hook(s).is_none() {
        s.push(TValue::NIL);
        return Ok(1);
    }
    rooted_debug(s, gethook_inner)
}

fn gethook_inner(s: &mut lua_State) -> Results {
    let target = Target::new(s);
    let source = target.get(s);
    let Some(hook) = current_hook(source) else {
        s.push(TValue::NIL);
        return Ok(1);
    };
    let mask = hook_mask(source) as u8;
    let count = hook_period(source);
    let key = source.identity();
    let value = if ptr::fn_addr_eq(hook, debug_hook()) {
        target.check(s, 1)?;
        hook_lookup(s, key).ok_or_else(|| memory(s))?.1
    } else {
        s.api_string(b"external hook").ok_or_else(|| memory(s))?
    };
    s.push(value);
    let mut buf = [0; 3];
    let mut len = 0;
    for (ch, bit) in MASKS {
        if mask & bit != 0 {
            buf[len] = ch;
            len += 1;
        }
    }
    let pattern = s.api_string(&buf[..len]).ok_or_else(|| memory(s))?;
    s.push(pattern);
    s.push(TValue::integer(count.into()));
    Ok(3)
}

/// Invoked through the ordinary protected hook boundary. A child can
/// inherit the trigger settings without a Lua hook in the registry yet.
#[cfg_attr(feature = "c-api", unsafe(no_mangle))]
unsafe extern "C" fn rs_db_hook(l: *mut lua_State, ar: *const lua_Debug) -> c_int {
    const EVENTS: [&[u8]; 5] = [b"call", b"return", b"line", b"count", b"tail call"];
    let s = unsafe { &mut *l };
    let Some((table, f)) = hook_lookup(s, s.identity()) else {
        return memory(s);
    };
    if f.tt & 15 != LUA_TFUNCTION {
        return LUA_OK;
    }
    let event = unsafe { (*ar).event } as usize;
    let line = unsafe { (*ar).currentline };
    // Root the weak-table result before interning. Invoke the hook once.
    s.push(table);
    s.push(f);
    let Some(name) = s.api_string(EVENTS[event]) else {
        s.pop_slots(2);
        return memory(s);
    };
    s.push(name);
    s.push(if line < 0 {
        TValue::NIL
    } else {
        TValue::integer(line.into())
    });
    // End every state borrow before the nested invocation. A failure
    // propagates its original error object to the enclosing C guard.
    unsafe { luaD_callnoyield(l, 2, 0) }
}

fn traceback(s: &mut lua_State) -> Results {
    rooted_debug(s, traceback_inner)
}

fn traceback_inner(s: &mut lua_State) -> Results {
    let target = Target::new(s);
    let arg = target.arg;
    let msg = match s.stack_value(arg) {
        None | Some(TValue { tt: LUA_TNIL, .. }) => None,
        Some(v) if !matches!(v.tt & 15, LUA_TSTRING | LUA_TNUMBER) => {
            s.push(v);
            return Ok(1);
        }
        _ => Some(string(s, arg)?),
    };
    let level = optional_integer(s, arg + 1, c_int::from(target.other.is_none()))?;
    let l = ptr::from_mut(s);
    let from = target.other.unwrap_or(l);
    unsafe { trace::build(l, from, msg.as_ref().map(c_bytes), level)? };
    Ok(1)
}

// Use the C host's buffered streams so a preceding read or ungetc by the
// embedding program is visible here, just as it is for luaL_loadfilex.
#[allow(improper_ctypes, reason = "lua_State is opaque to the C wrapper")]
unsafe extern "C" {
    #[cfg(feature = "c-api")]
    fn rs_wrap_db_debug(l: *mut lua_State) -> c_int;
    #[cfg_attr(target_os = "macos", link_name = "__stdinp")]
    #[cfg(not(windows))]
    static mut stdin: *mut c_void;
    #[cfg_attr(target_os = "macos", link_name = "__stderrp")]
    #[cfg(not(windows))]
    static mut stderr: *mut c_void;
    fn fgets(buf: *mut c_char, count: c_int, stream: *mut c_void) -> *mut c_char;
    fn fputs(data: *const c_char, stream: *mut c_void) -> c_int;
    fn fflush(stream: *mut c_void) -> c_int;
}

#[cfg_attr(feature = "c-api", unsafe(no_mangle))]
unsafe extern "C" fn rs_db_debug(l: *mut lua_State) -> c_int {
    let mut buf = [0 as c_char; 250];
    loop {
        let line = unsafe {
            fputs(c"lua_debug> ".as_ptr(), super::stream!(stderr, 2));
            fflush(super::stream!(stderr, 2));
            fgets(
                buf.as_mut_ptr(),
                buf.len() as c_int,
                super::stream!(stdin, 0),
            )
        };
        if line.is_null() {
            return 0;
        }
        let command = unsafe { CStr::from_ptr(line) };
        if command == c"cont\n" {
            return 0;
        }
        let status = unsafe {
            (*l).load_buffer(
                command.to_bytes(),
                c"=(debug command)".as_ptr(),
                c"t".as_ptr(),
            )
        };
        // Each command has its own protected boundary. Do not retain a
        // state reference over an arbitrary command or its __tostring.
        if status != LUA_OK || unsafe { luaD_pcall(l, 0, 0, 0) } != LUA_OK {
            let message = match unsafe { tolstring(l, -1) } {
                Ok(v) => v.string().unwrap(),
                Err(rc) => return -rc,
            };
            unsafe {
                fputs(
                    string_view(message).as_ptr().cast(),
                    super::stream!(stderr, 2),
                );
                fputs(c"\n".as_ptr(), super::stream!(stderr, 2));
                fflush(super::stream!(stderr, 2));
            }
        }
        let s = unsafe { &mut *l };
        s.set_top(s.base_index());
    }
}

#[cfg(not(feature = "c-api"))]
use rs_db_debug as rs_wrap_db_debug;

fn debug_hook() -> Hook {
    #[cfg(feature = "c-api")]
    unsafe {
        rs_debug_hook
    }
    #[cfg(not(feature = "c-api"))]
    {
        DEBUG_HOOK
    }
}
