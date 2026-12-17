#![cfg_attr(
    not(feature = "c-api"),
    allow(unused_unsafe, reason = "C wrapper statics become Rust function items")
)]
//! Lua 5.5 UTF-8 library. Lua strings are byte sequences and the lax
//! format includes five- and six-byte encodings through 0x7fff_ffff.
use super::lcheck;
use crate::core::string_view;
use crate::{core::lstate::lua_State, defs::lobject::TValue, ffi::lua::*};
use std::ffi::c_int;

const INVALID: &[u8] = b"invalid UTF-8 code";
const CONTINUATION: &[u8] = b"initial position is a continuation byte";
const PATTERN: &[u8] = b"[\0-\x7f\xc2-\xfd][\x80-\xbf]*";

type Results = Result<c_int, Failure>;

// Name resolution can re-enter Lua through the registry. Defer diagnostics
// until all stack and string borrows have ended and scratch buffers are free.
enum Failure {
    Argument(c_int, &'static [u8]),
    Type(c_int, &'static [u8]),
    Message(&'static [u8]),
    Memory,
}

impl Failure {
    #[cold]
    unsafe fn raise(self, l: *mut lua_State) -> c_int {
        unsafe {
            match self {
                Self::Argument(arg, reason) => lcheck::arg_error(l, arg, reason),
                Self::Type(arg, expected) => lcheck::type_error(l, arg, expected),
                Self::Message(message) => lcheck::error(&mut *l, message),
                Self::Memory => lcheck::fail_memory(&mut *l),
            }
        }
    }
}

fn continuation(byte: u8) -> bool {
    byte & 0xc0 == 0x80
}

fn is_cont_at(bytes: &[u8], pos: usize) -> bool {
    bytes.get(pos).is_some_and(|&b| continuation(b))
}

/// A short tail, a stray continuation and a non-minimal encoding are
/// invalid even in lax mode. Only strict mode requires a Unicode scalar.
fn decode(bytes: &[u8], lax: bool) -> Option<(u32, usize)> {
    const MIN: [u32; 7] = [0, 0, 0x80, 0x800, 0x10000, 0x200000, 0x4000000];
    let first = *bytes.first()?;
    if first.is_ascii() {
        return Some((first.into(), 1));
    }
    let width = first.leading_ones() as usize;
    if !(2..=6).contains(&width) {
        return None;
    }
    let mut code = u32::from(first & (0x7f >> width));
    for &byte in bytes.get(1..width)? {
        if !continuation(byte) {
            return None;
        }
        code = (code << 6) | u32::from(byte & 63);
    }
    if code < MIN[width] || (!lax && char::from_u32(code).is_none()) {
        return None;
    }
    Some((code, width))
}

fn encode(mut code: u32, out: &mut [u8]) -> usize {
    let width = match code {
        0..=0x7f => {
            out[0] = code as u8;
            return 1;
        }
        0x80..=0x7ff => 2,
        0x800..=0xffff => 3,
        0x10000..=0x1fffff => 4,
        0x200000..=0x3ffffff => 5,
        _ => 6,
    };
    for byte in out[1..width].iter_mut().rev() {
        *byte = 0x80 | (code as u8 & 63);
        code >>= 6;
    }
    out[0] = (0xff << (8 - width)) | code as u8;
    width
}

#[cold]
fn converted_integer(arg: c_int, v: TValue) -> Result<i64, Failure> {
    let number = v.numeric().ok_or(Failure::Type(arg, b"number"))?;
    number.to_integer().ok_or(Failure::Argument(
        arg,
        b"number has no integer representation",
    ))
}

#[inline]
fn integer(s: &lua_State, arg: c_int) -> Result<i64, Failure> {
    let v = s.stack_value(arg).unwrap_or(TValue::NIL);
    v.as_integer().map_or_else(|| converted_integer(arg, v), Ok)
}

/// Return a one-based position, with zero for an index before the string.
/// Adding the negative index directly also handles math.mininteger.
#[inline]
fn position(s: &lua_State, arg: c_int, default: usize, len: usize) -> Result<usize, Failure> {
    let Some(v) = s.stack_value(arg).filter(|v| v.tt != LUA_TNIL) else {
        return Ok(default);
    };
    let n = match v.as_integer() {
        Some(i) => i,
        None => converted_integer(arg, v)?,
    };
    Ok(if n < 0 {
        (len as i64 + n + 1).max(0)
    } else {
        n
    } as usize)
}

#[cold]
fn converted_string(s: &mut lua_State, value: TValue) -> Result<TValue, Failure> {
    let mut buffer = [0u8; 64];
    let Some(n) = value.luaO_tostringbuff(&mut buffer) else {
        return Err(Failure::Type(1, b"string"));
    };
    let string = s.api_string(&buffer[..n]).ok_or(Failure::Memory)?;
    s.put(s.base, string);
    s.luaC_checkGC();
    Ok(string)
}

#[inline]
fn with_string(s: &mut lua_State, op: impl FnOnce(&mut lua_State, &[u8]) -> Results) -> Results {
    let value = s.stack_value(1).unwrap_or(TValue::NIL);
    let p = match value.string() {
        Some(p) => p,
        None => converted_string(s, value)?.string().unwrap(),
    };
    // All operations leave the string rooted in argument one. Growing
    // the stack can relocate its slot, but never the string allocation.
    let bytes = unsafe { string_view(p).as_bytes() };
    op(s, bytes)
}

fn utflen(s: &mut lua_State, bytes: &[u8]) -> Results {
    let start = position(s, 2, 1, bytes.len())?;
    let end = position(s, 3, bytes.len(), bytes.len())?;
    let lax = s.stack_value(4).is_some_and(TValue::truth);
    if start == 0 || start > bytes.len() + 1 {
        return Err(Failure::Argument(2, b"initial position out of bounds"));
    }
    if end > bytes.len() {
        return Err(Failure::Argument(3, b"final position out of bounds"));
    }
    let mut pos = start - 1;
    // Strict whole suffixes can use the standard bulk Unicode validator.
    // A partial range can end inside its last valid multibyte sequence.
    if !lax && end == bytes.len() && end - pos >= 32 {
        match std::str::from_utf8(&bytes[pos..]) {
            Ok(text) => s.push(TValue::integer(text.chars().count() as i64)),
            Err(err) => {
                s.push(TValue::NIL);
                s.push(TValue::integer((pos + err.valid_up_to() + 1) as i64));
                return Ok(2);
            }
        }
        return Ok(1);
    }
    let mut count = 0;
    while pos < end {
        let Some((_, width)) = decode(&bytes[pos..], lax) else {
            s.push(TValue::NIL);
            s.push(TValue::integer(pos as i64 + 1));
            return Ok(2);
        };
        count += 1;
        pos += width;
    }
    s.push(TValue::integer(count));
    Ok(1)
}

fn codepoint(s: &mut lua_State, bytes: &[u8]) -> Results {
    let start = position(s, 2, 1, bytes.len())?;
    let end = position(s, 3, start, bytes.len())?;
    let lax = s.stack_value(4).is_some_and(TValue::truth);
    if start == 0 {
        return Err(Failure::Argument(2, b"out of bounds"));
    }
    if end > bytes.len() {
        return Err(Failure::Argument(3, b"out of bounds"));
    }
    if start > end {
        return Ok(0);
    }
    let bound = end - start + 1;
    if bound > c_int::MAX as usize {
        return Err(Failure::Message(b"string slice too long"));
    }
    if !s.reserve(bound) {
        return Err(Failure::Message(b"stack overflow (string slice too long)"));
    }
    let top = s.top;
    let mut pos = start - 1;
    // The interval limits starting positions. Its last sequence can
    // continue past the end of the requested interval.
    while pos < end {
        let Some((code, width)) = decode(&bytes[pos..], lax) else {
            return Err(Failure::Message(INVALID));
        };
        s.push(TValue::integer(code.into()));
        pos += width;
    }
    Ok((s.top - top) as c_int)
}

fn encode_args(s: &mut lua_State, out: &mut [u8]) -> Results {
    let mut used = 0;
    for arg in 1..=(s.top - s.base) as c_int {
        let code = integer(s, arg)?;
        if !(0..=0x7fff_ffff).contains(&code) {
            return Err(Failure::Argument(arg, b"value out of range"));
        }
        used += encode(code as u32, &mut out[used..]);
    }
    let result = s.api_string(&out[..used]).ok_or(Failure::Memory)?;
    s.push(result);
    s.luaC_checkGC();
    Ok(1)
}

fn utfchar(s: &mut lua_State) -> Results {
    // Each argument occupies a stack slot, so the stack limit also
    // bounds this multiplication. Large buffers use the host allocator.
    let size = (s.top - s.base) * 6;
    let mut small = [0; 96];
    if size <= small.len() {
        return encode_args(s, &mut small);
    }
    let mut buf = s.vector(size, 0).ok_or(Failure::Memory)?;
    let result = encode_args(s, &mut buf);
    buf.release(s.alloc);
    result
}

#[inline]
fn starts_in(block: [u8; 8]) -> i64 {
    let word = u64::from_ne_bytes(block);
    let starts = (!word | (word << 1)) & 0x8080_8080_8080_8080;
    i64::from(starts.count_ones())
}

fn offset(s: &mut lua_State, bytes: &[u8]) -> Results {
    let mut n = integer(s, 2)?;
    let default = if n >= 0 { 1 } else { bytes.len() + 1 };
    let start = position(s, 3, default, bytes.len())?;
    if start == 0 || start > bytes.len() + 1 {
        return Err(Failure::Argument(3, b"position out of bounds"));
    }
    let mut pos = start - 1;
    if n == 0 {
        while pos > 0 && is_cont_at(bytes, pos) {
            pos -= 1;
        }
    } else if is_cont_at(bytes, pos) {
        return Err(Failure::Message(CONTINUATION));
    } else if n < 0 {
        // Walk complete words backwards, leaving the target and byte
        // zero to the scalar loop (including malformed leading bytes).
        while n < -8 && pos > 8 {
            let block = bytes[pos - 8..pos].try_into().unwrap();
            n += starts_in(block);
            pos -= 8;
        }
        while n < 0 && pos > 0 {
            pos -= 1;
            while pos > 0 && is_cont_at(bytes, pos) {
                pos -= 1;
            }
            n += 1;
        }
    } else {
        n -= 1;
        // Skip full words for distant positions. Each byte whose high
        // bits differ from 10 contributes a start, in either byte order.
        if n > 8 && pos < bytes.len() {
            for &block in bytes[pos + 1..].as_chunks::<8>().0 {
                let count = starts_in(block);
                if count >= n {
                    break;
                }
                n -= count;
                pos += 8;
            }
        }
        // Count boundaries as we scan. The position past the final byte
        // is also a valid boundary, even for a truncated sequence.
        while n > 0 && pos < bytes.len() {
            pos += 1;
            n -= i64::from(!is_cont_at(bytes, pos));
        }
    }
    if n != 0 {
        s.push(TValue::NIL);
        return Ok(1);
    }
    // Lua 5.5 returns an inclusive pair, even for the position just
    // beyond the end. It walks byte boundaries without decoding.
    if is_cont_at(bytes, pos) {
        return Err(Failure::Message(CONTINUATION));
    }
    s.push(TValue::integer(pos as i64 + 1));
    if bytes.get(pos).is_some_and(|b| !b.is_ascii()) {
        while is_cont_at(bytes, pos + 1) {
            pos += 1;
        }
    }
    s.push(TValue::integer(pos as i64 + 1));
    Ok(2)
}

fn iter(s: &mut lua_State, bytes: &[u8], lax: bool) -> Results {
    let mut pos = s.stack_value(2).and_then(TValue::to_integer).unwrap_or(0) as usize;
    while is_cont_at(bytes, pos) {
        pos += 1;
    }
    if pos >= bytes.len() {
        return Ok(0);
    }
    let Some((code, width)) = decode(&bytes[pos..], lax) else {
        return Err(Failure::Message(INVALID));
    };
    if is_cont_at(bytes, pos + width) {
        return Err(Failure::Message(INVALID));
    }
    s.push(TValue::integer(pos as i64 + 1));
    s.push(TValue::integer(code.into()));
    Ok(2)
}

fn codes(s: &mut lua_State, bytes: &[u8]) -> Results {
    if is_cont_at(bytes, 0) {
        return Err(Failure::Argument(1, INVALID));
    }
    let lax = s.stack_value(2).is_some_and(TValue::truth);
    let f = unsafe {
        if lax {
            rs_utf8_fn_lax
        } else {
            rs_utf8_fn_strict
        }
    };
    let iterator = s.luaF_newCclosure(f, 0).ok_or(Failure::Memory)?;
    s.push(iterator);
    s.push(s.slot(s.base));
    s.push(TValue::integer(0));
    Ok(3)
}

fn open(s: &mut lua_State) -> Results {
    let funcs: [(&[u8], lua_CFunction); 5] = unsafe {
        [
            (b"offset", rs_utf8_fn_offset),
            (b"codepoint", rs_utf8_fn_codepoint),
            (b"char", rs_utf8_fn_char),
            (b"len", rs_utf8_fn_len),
            (b"codes", rs_utf8_fn_codes),
        ]
    };
    let lib = s
        .create_table::<true>(0, funcs.len() + 1)
        .ok_or(Failure::Memory)?;
    s.push(lib);
    let table = lib.table().unwrap();
    for (name, func) in funcs {
        let key = s.api_string(name).ok_or(Failure::Memory)?;
        let value = s.luaF_newCclosure(func, 0).ok_or(Failure::Memory)?;
        unsafe { (*table).luaH_set(s.alloc, key, value) }.ok_or(Failure::Memory)?;
        s.heap.barrier(key);
    }
    let key = s.api_string(b"charpattern").ok_or(Failure::Memory)?;
    // The key has not yet been inserted when allocating the pattern.
    s.push(key);
    let value = s.api_string(PATTERN).ok_or(Failure::Memory)?;
    s.top -= 1;
    unsafe { (*table).luaH_set(s.alloc, key, value) }.ok_or(Failure::Memory)?;
    s.heap.barrier(key);
    s.heap.barrier(value);
    s.luaC_checkGC();
    Ok(1)
}

// src/c_api/shim/utf8.inc supplies stable C callback addresses. Rust returns an
// error status and a stack object before the C guard raises the error.
#[cfg(feature = "c-api")]
unsafe extern "C" {
    static rs_utf8_fn_offset: lua_CFunction;
    static rs_utf8_fn_codepoint: lua_CFunction;
    static rs_utf8_fn_char: lua_CFunction;
    static rs_utf8_fn_len: lua_CFunction;
    static rs_utf8_fn_codes: lua_CFunction;
    static rs_utf8_fn_strict: lua_CFunction;
    static rs_utf8_fn_lax: lua_CFunction;
}

macro_rules! entry {
    ($symbol:ident, $op:expr) => {
        #[cfg_attr(feature = "c-api", unsafe(no_mangle))]
        pub(super) unsafe extern "C" fn $symbol(l: *mut lua_State) -> c_int {
            match $op(unsafe { &mut *l }) {
                Ok(n) => n,
                Err(failure) => -unsafe { failure.raise(l) },
            }
        }
    };
}

entry!(rs_luaopen_utf8, open);
macro_rules! utf8_functions {
    ($($wrapper:ident => $symbol:ident, $op:expr;)+) => {
        $(entry!($symbol, $op);)+
        #[cfg(not(feature = "c-api"))]
        use self::{$($symbol as $wrapper),+};

        #[cfg(all(feature = "rust-api", feature = "c-api"))]
        pub(super) const COUNT: usize = [$(stringify!($symbol)),+].len();

        #[cfg(all(feature = "rust-api", feature = "c-api"))]
        pub(super) fn bodies() -> [super::builtin::Entry; COUNT] {
            // SAFETY: immutable callback addresses supplied by src/c_api/shim/utf8.inc.
            [$( (unsafe { $wrapper }, |l| {
                let result = $op(unsafe { &mut *l });
                result.map_err(|err| unsafe { err.raise(l) })
            }) ),+]
        }
    }
}

utf8_functions! {
    rs_utf8_fn_char => rs_utf8_char, utfchar;
    rs_utf8_fn_offset => rs_utf8_offset, |s| with_string(s, offset);
    rs_utf8_fn_codepoint => rs_utf8_codepoint, |s| with_string(s, codepoint);
    rs_utf8_fn_len => rs_utf8_len, |s| with_string(s, utflen);
    rs_utf8_fn_codes => rs_utf8_codes, |s| with_string(s, codes);
    rs_utf8_fn_strict => rs_utf8_strict, |s| with_string(s, |s, b| iter(s, b, false));
    rs_utf8_fn_lax => rs_utf8_lax, |s| with_string(s, |s, b| iter(s, b, true));
}

// Only use the non-allocating paths. Errors are raised by the regular
// callback, with its frame intact for diagnostics and message handlers.
#[inline]
pub(crate) fn scan_call(s: &mut lua_State, a: usize, f: lua_CFunction) -> Option<(TValue, TValue)> {
    let op = if std::ptr::fn_addr_eq(f, unsafe { rs_utf8_fn_len } as lua_CFunction) {
        utflen
    } else if std::ptr::fn_addr_eq(f, unsafe { rs_utf8_fn_offset } as lua_CFunction) {
        offset
    } else {
        return None;
    };
    if a + 1 >= s.top || s.slot(a + 1).string().is_none() {
        return None;
    }
    let base = s.base;
    let top = s.top;
    s.base = a + 1;
    let result = with_string(s, op);
    s.base = base;
    s.top = top;
    let count = result.ok()?;
    Some((
        s.slot(top),
        if count == 2 {
            s.slot(top + 1)
        } else {
            TValue::NIL
        },
    ))
}
