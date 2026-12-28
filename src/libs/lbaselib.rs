//! Lua 5.5 base functions, called through the C error boundary in base.inc.
use super::{
    lcheck::{rs_aux_checkoption_impl, rs_aux_integer_impl},
    loadfile::load_file,
};
use crate::core::GcRequest;
use crate::core::string_view;
use crate::{
    core::{
        lapi::{api_raw_put, push_string_result, type_name},
        ldo::protected_call,
        lresume::rs_call_impl,
        lstate::lua_State,
        ltm::{luaT_callTM, luaV_get, luaV_set},
        lvm::runtime::{concat_api, error, memory},
        lzio::ReaderBuffer,
    },
    defs::lobject::TValue,
    ffi::lua::*,
};
use std::{
    ffi::{CStr, c_char, c_int},
    io::Write,
};

type Results = Result<c_int, c_int>;

macro_rules! base_functions {
    ($($op:ident => $name:ident),+ $(,)?) => {
        #[derive(Clone, Copy, PartialEq)]
        enum Op { $($op),+ }

        #[cfg(not(feature = "c-api"))]
        pub(crate) use callbacks::{$($op),+};
        #[cfg(feature = "c-api")]
        #[allow(improper_ctypes, reason = "C receives only an opaque lua_State pointer")]
        unsafe extern "C" {
            $(
                #[link_name = concat!("rs_wrap_base_", stringify!($name))]
                pub(crate) fn $op(l: *mut lua_State) -> c_int;
            )+
        }
        const FUNCTIONS: &[(Op, &str, lua_CFunction)] = &[
            $((Op::$op, stringify!($name), $op)),+
        ];

        mod callbacks {
            use super::*;
            $(
                #[cfg_attr(any(feature = "c-api",not(feature = "rust-api")),unsafe(export_name = concat!("rs_base_", stringify!($name))))]
                pub(crate) unsafe extern "C" fn $op(l: *mut lua_State) -> c_int {
                    unsafe { evaluate(l, Op::$op) }.unwrap_or_else(|rc| -rc)
                }
            )+
        }
    }
}

base_functions!(
    Assert => assert, CollectGarbage => collectgarbage, DoFile => dofile,
    Error => error, GetMetatable => getmetatable, IPairs => ipairs, IPairsAux => ipairsaux,
    LoadFile => loadfile, Load => load, Next => next, Pairs => pairs,
    PCall => pcall, Print => print, Warn => warn, RawEqual => rawequal,
    RawLen => rawlen, RawGet => rawget, RawSet => rawset, Select => select,
    SetMetatable => setmetatable, ToNumber => tonumber, ToString => tostring,
    Type => type, XPCall => xpcall,
);

// Only at GC-safe points with static or independently owned bytes.
fn result_string(s: &mut lua_State, bytes: &[u8]) -> Result<TValue, c_int> {
    s.api_string(bytes).ok_or_else(|| memory(s))
}

fn metafield(s: &mut lua_State, obj: TValue, key: &'static [u8]) -> Result<TValue, c_int> {
    let Some(t) = s.metatable(obj).table() else {
        return Ok(TValue::NIL);
    };
    // Callers retain the receiver in an argument slot. Its metatable
    // stays reachable across emergency GC while interning the static key.
    let name = result_string(s, key)?;
    Ok(unsafe { (*t).luaH_get(name) })
}

fn where_prefix(s: &lua_State, level: c_int) -> Vec<u8> {
    let mut result = Vec::new();
    if let Some((id, line)) = s.caller_location(level) {
        let len = id.iter().position(|b| *b == 0).unwrap_or(id.len());
        result.extend_from_slice(&id[..len]);
        write!(result, ":{line}: ").unwrap();
    }
    result
}

#[cold]
fn failure(s: &mut lua_State, reason: &[u8]) -> c_int {
    let mut msg = where_prefix(s, 1);
    msg.extend_from_slice(reason);
    error(s, &msg)
}

#[cold]
fn arg_error(s: &mut lua_State, index: c_int, reason: &[u8]) -> c_int {
    super::lcheck::argument(s, index, reason)
}

// __name is a C string for diagnostics; preserve arbitrary bytes up to NUL.
fn append_kind(
    s: &mut lua_State,
    v: Option<TValue>,
    label_light: bool,
    msg: &mut Vec<u8>,
) -> Result<(), c_int> {
    if let Some(v) = v
        && let Some(t) = metafield(s, v, b"__name")?.string()
    {
        msg.extend_from_slice(unsafe { CStr::from_ptr(string_view(t).as_ptr().cast()) }.to_bytes());
    } else if label_light && v.is_some_and(|v| v.tt == LUA_TLIGHTUSERDATA) {
        msg.extend_from_slice(b"light userdata");
    } else {
        let tag = v.map_or(LUA_TNONE, |v| (v.tt & 15).into());
        msg.extend_from_slice(type_name(tag).to_bytes());
    }
    Ok(())
}

#[cold]
fn type_error(s: &mut lua_State, index: c_int, expected: &[u8]) -> c_int {
    let mut msg = expected.to_vec();
    msg.extend_from_slice(b" expected, got ");
    if let Err(rc) = append_kind(s, s.stack_value(index), true, &mut msg) {
        return rc;
    }
    arg_error(s, index, &msg)
}

fn any(s: &mut lua_State, index: c_int) -> Result<TValue, c_int> {
    s.stack_value(index)
        .ok_or_else(|| arg_error(s, index, b"value expected"))
}

fn check_type(s: &mut lua_State, index: c_int, tag: u8) -> Result<TValue, c_int> {
    s.stack_value(index)
        .filter(|v| v.tt & 15 == tag)
        .ok_or_else(|| type_error(s, index, type_name(tag.into()).to_bytes()))
}

fn integer(s: &mut lua_State, index: c_int) -> Result<i64, c_int> {
    let n = s
        .stack_value(index)
        .and_then(TValue::numeric)
        .ok_or_else(|| type_error(s, index, b"number"))?;
    n.to_integer()
        .ok_or_else(|| arg_error(s, index, b"number has no integer representation"))
}

fn opt_integer(s: &mut lua_State, index: c_int, default: i64) -> Result<i64, c_int> {
    if s.stack_value(index).is_none_or(|v| v.tt == LUA_TNIL) {
        Ok(default)
    } else {
        integer(s, index)
    }
}

fn raise(s: &mut lua_State, object: TValue, level: c_int) -> c_int {
    // luaB_error keeps the message at index 1. The location and final
    // concatenation are distinct Lua allocations and GC checkpoints.
    s.set_top(s.base_index());
    s.push(object);
    if level > 0 && object.string().is_some() {
        let status = super::lcheck::push_where(s, level);
        if status != LUA_OK {
            return status;
        }
        // Read the rooted argument again after possible stack relocation.
        s.push(s.slot(s.base_index()));
        let start = s.top_index() - 2;
        // SAFETY: both operands are live in the current C frame. No slot
        // addresses or borrowed string bytes survive concatenation.
        if let Err(status) = unsafe { concat_api(s, start, 2) } {
            return status;
        }
    }
    s.error_status()
}

fn parse_base(mut bytes: &[u8], base: u32) -> Option<i64> {
    while bytes.first().is_some_and(|b| matches!(b, b' ' | 9..=13)) {
        bytes = &bytes[1..];
    }
    while bytes.last().is_some_and(|b| matches!(b, b' ' | 9..=13)) {
        bytes = &bytes[..bytes.len() - 1];
    }
    let (negative, digits) = match bytes {
        [b'-', digits @ ..] => (true, digits),
        [b'+', digits @ ..] => (false, digits),
        digits => (false, digits),
    };
    if digits.is_empty() {
        return None;
    }
    let mut n = 0i64;
    for &b in digits {
        let digit = char::from(b).to_digit(base)?;
        n = n.wrapping_mul(base.into()).wrapping_add(digit.into());
    }
    Some(if negative { n.wrapping_neg() } else { n })
}

fn tonumber(s: &mut lua_State) -> Result<TValue, c_int> {
    if s.stack_value(2).is_none_or(|v| v.tt == LUA_TNIL) {
        return Ok(any(s, 1)?.numeric().unwrap_or(TValue::NIL));
    }
    let base = integer(s, 2)?;
    let Some(t) = s.string_at(1) else {
        return Err(type_error(s, 1, b"string"));
    };
    if !(2..=36).contains(&base) {
        return Err(arg_error(s, 2, b"base out of range"));
    }
    let bytes = t.as_bytes();
    Ok(parse_base(bytes, base as u32).map_or(TValue::NIL, TValue::integer))
}

fn scalar_string(s: &mut lua_State, v: TValue) -> Result<TValue, c_int> {
    if v.string().is_some() {
        return Ok(v);
    }
    let mut buf = [0u8; 64];
    if let Some(len) = v.luaO_tostringbuff(&mut buf) {
        return s.api_string(&buf[..len]).ok_or_else(|| memory(s));
    }
    Err(failure(s, b"'__tostring' must return a string"))
}

unsafe fn tostring(l: *mut lua_State, v: TValue) -> Result<TValue, c_int> {
    let s = unsafe { &mut *l };
    let method = metafield(s, v, b"__tostring")?;
    if method.tt != LUA_TNIL {
        let result = unsafe { luaT_callTM(l, method, &[v], true) }?;
        return scalar_string(unsafe { &mut *l }, result);
    }
    match v.tt & 15 {
        LUA_TSTRING | LUA_TNUMBER => scalar_string(s, v),
        LUA_TNIL => result_string(s, b"nil"),
        LUA_TBOOLEAN => result_string(s, if v.truth() { b"true" } else { b"false" }),
        _ => {
            let mut label = Vec::new();
            append_kind(s, Some(v), false, &mut label)?;
            let p = if v.tt == LUA_VLCF {
                unsafe { v.value.f as *const () }
            } else {
                unsafe { v.value.p.cast_const().cast() }
            };
            if p.is_null() {
                label.extend_from_slice(b": (nil)");
            } else {
                write!(label, ": {p:p}").unwrap();
            }
            result_string(s, &label)
        }
    }
}

unsafe fn print(l: *mut lua_State) -> Results {
    // print, io.write and io.stdout share the host's buffered stdout.
    use std::ffi::c_void;
    unsafe extern "C" {
        #[cfg_attr(target_os = "macos", link_name = "__stdoutp")]
        #[cfg(not(windows))]
        static mut stdout: *mut c_void;
        fn fwrite(p: *const c_void, size: usize, count: usize, file: *mut c_void) -> usize;
        fn fflush(file: *mut c_void) -> c_int;
    }
    let (base, top) = unsafe { ((*l).base_index(), (*l).top_index()) };
    for i in base..top {
        let text = unsafe { tostring(l, (*l).slot(i)) }?;
        let st = text.string().unwrap();
        unsafe {
            if i > base {
                fwrite(b"\t".as_ptr().cast(), 1, 1, super::stream!(stdout, 1));
            }
            fwrite(
                string_view(st).as_ptr().cast(),
                1,
                string_view(st).len(),
                super::stream!(stdout, 1),
            );
            (*l).luaC_checkGC();
        }
    }
    unsafe {
        fwrite(b"\n".as_ptr().cast(), 1, 1, super::stream!(stdout, 1));
        fflush(super::stream!(stdout, 1));
    }
    Ok(0)
}

fn select(s: &mut lua_State) -> Results {
    let n = (s.top_index() - s.base_index()) as i64;
    if let Some(t) = s.string_at(1)
        && t.as_bytes().first() == Some(&b'#')
    {
        s.push(TValue::integer(n - 1));
        return Ok(1);
    }
    let i = integer(s, 1)?;
    let i = if i < 0 { n + i } else { i.min(n) };
    if i < 1 {
        return Err(arg_error(s, 1, b"index out of range"));
    }
    Ok((n - i) as c_int)
}

// Raw operations and setmetatable return values in their input slots.
// A return hook observes the resulting offsets through lua_getinfo("r").
fn raw(s: &mut lua_State, op: Op) -> Results {
    let object = check_type(s, 1, LUA_TTABLE)?;
    let t = object.table().unwrap();
    let key = any(s, 2)?;
    if op == Op::RawGet {
        s.put(s.base_index() + 1, unsafe { (*t).luaH_get(key) });
        s.set_top(s.base_index() + 2);
    } else {
        let value = any(s, 3)?;
        api_raw_put(s, t, key, value)?;
        s.set_top(s.base_index() + 1);
    }
    Ok(1)
}

fn setmetatable(s: &mut lua_State) -> Results {
    let object = check_type(s, 1, LUA_TTABLE)?;
    let mt = s
        .stack_value(2)
        .filter(|v| v.tt == LUA_TNIL || v.table().is_some())
        .ok_or_else(|| type_error(s, 2, b"nil or table"))?;
    if metafield(s, object, b"__metatable")?.tt != LUA_TNIL {
        return Err(failure(s, b"cannot change a protected metatable"));
    }
    s.set_metatable(object, mt);
    s.set_top(s.base_index() + 1);
    Ok(1)
}

fn next(s: &mut lua_State) -> Results {
    let t = check_type(s, 1, LUA_TTABLE)?.table().unwrap();
    let key = s.stack_value(2).unwrap_or(TValue::NIL);
    let next = unsafe { (*t).luaH_next(key) }.map_err(|why| error(s, why))?;
    s.set_top(s.base_index() + 1);
    if let Some((k, v)) = next {
        s.push(k);
        s.push(v);
        Ok(2)
    } else {
        s.push(TValue::NIL);
        Ok(1)
    }
}

unsafe extern "C" fn return_four(_: *mut lua_State, _: c_int, _: isize) -> c_int {
    4
}
unsafe extern "C" fn return_values(l: *mut lua_State, _: c_int, _: isize) -> c_int {
    let s = unsafe { &*l };
    (s.top_index() - s.base_index() - 1) as c_int
}
unsafe fn pairs(l: *mut lua_State) -> Results {
    let s = unsafe { &mut *l };
    let obj = any(s, 1)?;
    let method = metafield(s, obj, b"__pairs")?;
    if method.tt == LUA_TNIL {
        let generator = s.luaF_newCclosure(Next, 0).ok_or_else(|| memory(s))?;
        s.push(generator);
        s.push(obj);
        s.push(TValue::NIL);
        s.push(TValue::NIL);
    } else {
        s.push(method);
        s.push(obj);
        let rc = unsafe { rs_call_impl(l, 1, 4, 0, Some(return_four)) };
        if rc != LUA_OK {
            return Err(rc);
        }
    }
    Ok(4)
}

unsafe fn ipairsaux(l: *mut lua_State) -> Results {
    let s = unsafe { &mut *l };
    // A present array element cannot invoke __index. Leave holes, hash
    // keys, conversions and errors to the ordinary VM lookup.
    if let Some(i) = s.stack_value(2).and_then(TValue::as_integer)
        && let Some(t) = s.stack_value(1).and_then(TValue::table)
        && let Some(v) = unsafe { (*t).array_value(i.wrapping_add(1)) }
        && v.tt != LUA_TNIL
    {
        s.push(TValue::integer(i.wrapping_add(1)));
        s.push(v);
        return Ok(2);
    }
    let index = TValue::integer(integer(s, 2)?.wrapping_add(1));
    let obj = any(s, 1)?;
    let value = unsafe { luaV_get(l, obj, index) }?;
    let s = unsafe { &mut *l };
    if value.tt == LUA_TNIL {
        s.push(value);
        Ok(1)
    } else {
        s.push(index);
        s.push(value);
        Ok(2)
    }
}

unsafe fn protected(l: *mut lua_State, handler: bool) -> Results {
    let s = unsafe { &mut *l };
    let n = s.top_index() - s.base_index();
    let (skip, nargs, errfunc) = if handler {
        check_type(s, 2, LUA_TFUNCTION)?;
        // Keep the function and handler rooted before [true, f, args...].
        let end = s.top_index();
        s.set_top(end + 2);
        for at in (s.base_index() + 2..end).rev() {
            s.put(at + 2, s.slot(at));
        }
        s.put(s.base_index() + 2, TValue::boolean(true));
        s.put(s.base_index() + 3, s.slot(s.base_index()));
        (2, n - 2, 2)
    } else {
        any(s, 1)?;
        let end = s.top_index();
        s.set_top(end + 1);
        for at in (s.base_index()..end).rev() {
            s.put(at + 1, s.slot(at));
        }
        s.put(s.base_index(), TValue::boolean(true));
        (0, n - 1, 0)
    };
    let status = unsafe {
        crate::core::lresume::rs_pcallk_impl(
            l,
            nargs as c_int,
            LUA_MULTRET,
            errfunc,
            skip as isize,
            Some(finish_protected),
        )
    };
    if status < 0 {
        return Err(-status);
    }
    Ok(unsafe { finish_protected(l, status, skip as isize) })
}

unsafe extern "C" fn finish_protected(l: *mut lua_State, status: c_int, ctx: isize) -> c_int {
    let s = unsafe { &mut *l };
    let skip = ctx as usize;
    if matches!(status, LUA_OK | LUA_YIELD) {
        (s.top_index() - s.base_index() - skip) as c_int
    } else {
        // Keep the original success flag and error below the two results.
        let object = s.slot(s.top_index() - 1);
        s.push(TValue::boolean(false));
        s.push(object);
        2
    }
}

// Like lua_tolstring, a number converted by these functions replaces the
// argument. This roots its NUL-terminated storage while calling the loader.
fn argument_string(s: &mut lua_State, index: c_int) -> Result<TValue, c_int> {
    let v = s.stack_value(index).unwrap_or(TValue::NIL);
    if v.string().is_some() {
        return Ok(v);
    }
    if v.tt & 15 != LUA_TNUMBER {
        return Err(type_error(s, index, b"string"));
    }
    let text = scalar_string(s, v)?;
    s.put(s.index(index).unwrap(), text);
    Ok(text)
}

fn string_ptr(v: TValue) -> *const c_char {
    v.string().map_or(std::ptr::null(), |p| unsafe {
        string_view(p).as_ptr().cast()
    })
}

fn opt_string(s: &mut lua_State, index: c_int) -> Result<*const c_char, c_int> {
    if s.stack_value(index).is_none_or(|v| v.tt == LUA_TNIL) {
        return Ok(std::ptr::null());
    }
    Ok(string_ptr(argument_string(s, index)?))
}

fn mode(s: &mut lua_State, index: c_int) -> Result<*const c_char, c_int> {
    let option = opt_string(s, index)?;
    if !option.is_null() && unsafe { CStr::from_ptr(option) }.to_bytes().contains(&b'B') {
        return Err(arg_error(s, index, b"invalid mode"));
    }
    Ok(option)
}

fn load_result(s: &mut lua_State, rc: c_int, env: Option<TValue>) -> c_int {
    let result = s.slot(s.top_index() - 1);
    if rc != LUA_OK {
        s.put(s.top_index() - 1, TValue::NIL);
        s.push(result);
        return 2;
    }
    if let Some(env) = env {
        s.push(env);
        if crate::core::upvalue::set(s, -2, 1).is_null() {
            s.pop_slots(1);
        }
    }
    1
}

unsafe fn loadfile(l: *mut lua_State, execute: bool) -> Results {
    let s = unsafe { &mut *l };
    let filename = opt_string(s, 1)?;
    if execute {
        s.set_top(s.base_index() + 1);
        let start = s.top_index();
        if unsafe { load_file(l, filename, c"bt".as_ptr()) }? != LUA_OK {
            return Err(LUA_ERRRUN);
        }
        let rc = unsafe { rs_call_impl(l, 0, LUA_MULTRET, 0, Some(return_values)) };
        if rc != LUA_OK {
            return Err(rc);
        }
        return Ok((unsafe { (*l).top_index() } - start) as c_int);
    }
    let mode = mode(s, 2)?;
    let env = s.stack_value(3);
    let rc = unsafe { load_file(l, filename, mode) }?;
    Ok(load_result(unsafe { &mut *l }, rc, env))
}

// Reacquire the validated arguments after invoking the reader. No raw
// pointer into an argument string needs to survive a re-entrant call.
fn reader_chunk(s: &mut lua_State, input: &[u8]) -> c_int {
    let name = string_ptr(s.stack_value(2).unwrap_or(TValue::NIL));
    let name = if name.is_null() {
        c"=(load)".as_ptr()
    } else {
        name
    };
    let mode = string_ptr(s.stack_value(3).unwrap_or(TValue::NIL));
    unsafe { s.parse_buffer(input, name, mode) }
}

unsafe fn load_reader(l: *mut lua_State) -> c_int {
    let s = unsafe { &mut *l };
    s.luaC_checkGC();
    // With two arguments the reader result itself will occupy slot 3.
    let has_mode = s.stack_value(3).is_some();
    let mut input = ReaderBuffer::new(s);
    let more = |input: &mut ReaderBuffer| -> Result<bool, c_int> {
        let s = unsafe { &mut *l };
        s.push(s.slot(s.base_index()));
        let rc = unsafe { protected_call(l, 0, 1) };
        if rc != LUA_OK {
            return Err(rc);
        }
        let s = unsafe { &mut *l };
        let v = s.slot(s.top_index() - 1);
        if v.tt == LUA_TNIL {
            s.pop_slots(1);
            return Ok(false);
        }
        if !matches!(v.tt & 15, LUA_TNUMBER | LUA_TSTRING) {
            return Err(failure(s, b"reader function must return a string"));
        }
        let value = argument_string(s, -1)?;
        let t = value.string().unwrap();
        // Keep the result rooted until the last use of its bytes, including
        // mode errors and any emergency collection during a buffer resize.
        let piece = unsafe { string_view(t).as_bytes() };
        if piece.is_empty() {
            s.pop_slots(1);
            return Ok(false);
        }
        if has_mode && input.bytes().is_empty() {
            let mode = string_ptr(s.stack_value(3).unwrap_or(TValue::NIL));
            let kind = if piece[0] == 0x1b { b'b' } else { b't' };
            if !mode.is_null() && !unsafe { CStr::from_ptr(mode) }.to_bytes().contains(&kind) {
                // A mode mismatch is known after the first byte. In
                // particular there must be no second reader invocation.
                return Err(reader_chunk(s, piece));
            }
        }
        if input.append(s, piece).is_none() {
            return Err(memory(s));
        }
        s.luaC_checkGC();
        s.pop_slots(1);
        Ok(true)
    };
    match more(&mut input) {
        Err(rc) => return rc,
        Ok(false) => (),
        Ok(true) => {
            if let Err(rc) = input.finish(more) {
                return rc;
            }
        }
    }
    reader_chunk(unsafe { &mut *l }, input.bytes())
}

unsafe fn load(l: *mut lua_State) -> Results {
    let s = unsafe { &mut *l };
    let source = if s
        .stack_value(1)
        .is_some_and(|v| matches!(v.tt & 15, LUA_TSTRING | LUA_TNUMBER))
    {
        Some(argument_string(s, 1)?)
    } else {
        None
    };
    let mode = mode(s, 3)?;
    let has_env = s.stack_value(4).is_some();
    let name = opt_string(s, 2)?;
    let rc = if let Some(source) = source {
        let t = source.string().unwrap();
        let bytes = unsafe { string_view(t).as_bytes() };
        let name = if name.is_null() {
            string_ptr(source)
        } else {
            name
        };
        unsafe { s.load_buffer(bytes, name, mode) }
    } else {
        check_type(s, 1, LUA_TFUNCTION)?;
        unsafe { load_reader(l) }
    };
    let s = unsafe { &mut *l };
    let env = has_env.then(|| s.slot(s.base_index() + 3));
    Ok(load_result(s, rc, env))
}

// Use the same non-throwing checks as luaL_checkoption and luaL_optinteger.
// A name lookup while reporting an argument error can re-enter the VM.
unsafe fn gc_option(
    l: *mut lua_State,
    index: c_int,
    default: *const c_char,
    names: &[*const c_char],
) -> Result<c_int, c_int> {
    let mut selected = 0;
    let status =
        unsafe { rs_aux_checkoption_impl(l, index, default, names.as_ptr(), &mut selected) };
    if status == LUA_OK {
        Ok(selected)
    } else {
        Err(status)
    }
}

unsafe fn gc_integer(l: *mut lua_State, index: c_int, default: i64) -> Result<i64, c_int> {
    let mut value = 0;
    let status = unsafe { rs_aux_integer_impl(l, index, true, default, &mut value) };
    if status == LUA_OK {
        Ok(value)
    } else {
        Err(status)
    }
}

unsafe fn collectgarbage(l: *mut lua_State) -> Result<TValue, c_int> {
    const MODES: &[*const c_char] = &[
        c"stop".as_ptr(),
        c"restart".as_ptr(),
        c"collect".as_ptr(),
        c"count".as_ptr(),
        c"step".as_ptr(),
        c"isrunning".as_ptr(),
        c"generational".as_ptr(),
        c"incremental".as_ptr(),
        c"param".as_ptr(),
        std::ptr::null(),
    ];
    const PARAMS: &[*const c_char] = &[
        c"minormul".as_ptr(),
        c"majorminor".as_ptr(),
        c"minormajor".as_ptr(),
        c"pause".as_ptr(),
        c"stepmul".as_ptr(),
        c"stepsize".as_ptr(),
        std::ptr::null(),
    ];
    // LUA_GCCOUNTB (4) is available only through the C API.
    let i = unsafe { gc_option(l, 1, c"collect".as_ptr(), MODES) }?;
    let op = i + c_int::from(i >= 4);
    let result = match op {
        3 => {
            let k = unsafe { lua_State::gc_control(l, GcRequest::Kilobytes) };
            let b = unsafe { lua_State::gc_control(l, GcRequest::Remainder) };
            return Ok(if k == -1 {
                TValue::NIL
            } else {
                TValue::float(f64::from(k) + f64::from(b) / 1024.0)
            });
        }
        5 => {
            let bytes = unsafe { gc_integer(l, 2, 0) }? as usize;
            unsafe { lua_State::gc_control(l, GcRequest::Step(bytes)) }
        }
        9 => {
            let param = unsafe { gc_option(l, 2, std::ptr::null(), PARAMS) }?;
            // Lua narrows to C int before testing whether this is a query.
            let value = unsafe { gc_integer(l, 3, -1) }? as c_int;
            // A blocked collection returns -1 here, not nil as in other modes.
            let previous = unsafe { lua_State::gc_control(l, GcRequest::Param(param, value)) };
            return Ok(TValue::integer(previous.into()));
        }
        _ => {
            let request = match op {
                0 => GcRequest::Stop,
                1 => GcRequest::Restart,
                2 => GcRequest::Collect,
                6 => GcRequest::IsRunning,
                7 => GcRequest::Generational,
                8 => GcRequest::Incremental,
                _ => unreachable!("checked collectgarbage option"),
            };
            unsafe { lua_State::gc_control(l, request) }
        }
    };
    Ok(match op {
        _ if result == -1 => TValue::NIL,
        5 | 6 => TValue::boolean(result != 0),
        7 | 8 => {
            // Both mode changes report the mode in effect before the call.
            let label: &[u8] = if result == 8 {
                b"incremental"
            } else {
                b"generational"
            };
            result_string(unsafe { &mut *l }, label)?
        }
        _ => TValue::integer(result.into()),
    })
}

unsafe fn evaluate(l: *mut lua_State, op: Op) -> Results {
    let s = unsafe { &mut *l };
    let result = match op {
        Op::Assert => {
            if any(s, 1)?.truth() {
                return Ok((s.top_index() - s.base_index()) as c_int);
            }
            // Remove the condition before the default message's GC
            // checkpoint. Even an explicitly supplied object stays rooted.
            for at in s.base_index() + 1..s.top_index() {
                s.put(at - 1, s.slot(at));
            }
            s.pop_slots(1);
            let default = result_string(s, b"assertion failed!")?;
            push_string_result(s, default);
            return Err(raise(s, s.slot(s.base_index()), 1));
        }
        Op::CollectGarbage => unsafe { collectgarbage(l) }?,
        Op::DoFile | Op::LoadFile => return unsafe { loadfile(l, op == Op::DoFile) },
        Op::Load => return unsafe { load(l) },
        Op::Error => {
            let level = opt_integer(s, 2, 1)? as c_int;
            return Err(raise(s, s.stack_value(1).unwrap_or(TValue::NIL), level));
        }
        Op::GetMetatable => {
            let v = any(s, 1)?;
            let field = metafield(s, v, b"__metatable")?;
            if field.tt == LUA_TNIL {
                s.metatable(v)
            } else {
                field
            }
        }
        Op::IPairs => {
            let obj = any(s, 1)?;
            let generator = s.luaF_newCclosure(IPairsAux, 0).ok_or_else(|| memory(s))?;
            s.push(generator);
            s.push(obj);
            s.push(TValue::integer(0));
            return Ok(3);
        }
        Op::IPairsAux => return unsafe { ipairsaux(l) },
        Op::Next => return next(s),
        Op::Pairs => return unsafe { pairs(l) },
        Op::PCall | Op::XPCall => return unsafe { protected(l, op == Op::XPCall) },
        Op::Print => return unsafe { print(l) },
        Op::RawEqual => TValue::boolean(any(s, 1)?.raw_equal(any(s, 2)?)),
        Op::RawGet | Op::RawSet => return raw(s, op),
        Op::RawLen => {
            let arg = s.stack_value(1).unwrap_or(TValue::NIL);
            let len = if let Some(t) = arg.table() {
                unsafe { (*t).luaH_getn(s.seed()) }
            } else if let Some(t) = s.string_at(1) {
                t.len()
            } else {
                return Err(type_error(s, 1, b"table or string"));
            };
            TValue::integer(len as i64)
        }
        Op::Select => return select(s),
        Op::SetMetatable => return setmetatable(s),
        Op::ToNumber => tonumber(s)?,
        Op::ToString => {
            let v = any(s, 1)?;
            unsafe { tostring(l, v) }?
        }
        Op::Type => {
            let v = any(s, 1)?;
            result_string(s, type_name((v.tt & 15).into()).to_bytes())?
        }
        Op::Warn => {
            // Validate all arguments before emitting even the first piece.
            // base.inc receives a piece count and calls the host from C.
            let count = (s.top_index() - s.base_index()) as c_int;
            for i in 1..=count.max(1) {
                argument_string(s, i)?;
            }
            #[cfg(not(feature = "c-api"))]
            {
                for i in 1..=count {
                    let text = unsafe { (&*l).string_at(i) }.unwrap();
                    let msg = text.as_ptr();
                    unsafe { super::lauxlib::emit_warning(l, msg.cast(), (i < count) as c_int) };
                }
                return Ok(0);
            }
            #[cfg(feature = "c-api")]
            return Ok(count);
        }
    };
    let s = unsafe { &mut *l };
    s.push(result);
    if matches!(op, Op::ToString | Op::Type)
        || (op == Op::CollectGarbage && result.string().is_some())
    {
        s.luaC_checkGC();
    }
    Ok(1)
}

unsafe fn field(l: *mut lua_State, globals: TValue, key: &str, v: TValue) -> Result<(), c_int> {
    let s = unsafe { &mut *l };
    // The version string may have no other root during emergency GC.
    s.push(v);
    let k = s.api_string(key.as_bytes());
    s.pop_slots(1);
    let k = k.ok_or_else(|| memory(s))?;
    unsafe { luaV_set(l, globals, k, v) }
}

unsafe fn register(l: *mut lua_State) -> Results {
    let s = unsafe { &mut *l };
    let registry = s.registry().table().unwrap();
    let globals = unsafe { (*registry).luaH_getint(2) };
    s.push(globals);
    for &(op, name, callback) in FUNCTIONS {
        if op == Op::IPairsAux {
            continue;
        }
        let s = unsafe { &mut *l };
        let function = s.luaF_newCclosure(callback, 0).ok_or_else(|| memory(s))?;
        unsafe { field(l, globals, name, function) }?;
    }
    // luaL_setfuncs installs both placeholders before luaopen_base
    // replaces them. A globals __newindex hook can observe all four writes.
    unsafe { field(l, globals, "_G", TValue::boolean(false)) }?;
    unsafe { field(l, globals, "_VERSION", TValue::boolean(false)) }?;
    unsafe { field(l, globals, "_G", globals) }?;
    let version = result_string(unsafe { &mut *l }, b"Lua 5.5")?;
    unsafe { field(l, globals, "_VERSION", version) }?;
    unsafe { (*l).luaC_checkGC() };
    Ok(1)
}

#[cfg_attr(feature = "c-api", unsafe(no_mangle))]
pub(super) unsafe extern "C" fn rs_base_open(l: *mut lua_State) -> c_int {
    unsafe { register(l) }.unwrap_or_else(|rc| -rc)
}

// Only synchronous bodies. pairs itself can suspend via __pairs.
#[cfg(all(feature = "rust-api", feature = "c-api"))]
pub(super) const BODIES: &[super::builtin::Entry] = &[
    (IPairsAux, |l| unsafe { evaluate(l, Op::IPairsAux) }),
    (Next, |l| unsafe { evaluate(l, Op::Next) }),
    (IPairs, |l| unsafe { evaluate(l, Op::IPairs) }),
    (Type, |l| unsafe { evaluate(l, Op::Type) }),
    (Assert, |l| unsafe { evaluate(l, Op::Assert) }),
    (ToNumber, |l| unsafe { evaluate(l, Op::ToNumber) }),
    (SetMetatable, |l| unsafe { evaluate(l, Op::SetMetatable) }),
];
