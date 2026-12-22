//! Lua 5.5 OS library for the default POSIX, 64-bit time configuration.
//! Calls into libc use the same process locale, timezone and stdio as the host.
use super::{
    lbuffer,
    lcheck::{argument, error, wrong_type},
};
use crate::core::string_view;
use crate::{
    core::{
        lmem::{Allocator, Vector},
        lstate::{close_state, lua_State},
        ltm::{luaV_get, luaV_set_mode},
        lvm::runtime::memory,
    },
    defs::lobject::TValue,
    ffi::lua::*,
};
use std::{
    ffi::{CStr, c_char, c_int, c_long},
    ptr::{null, null_mut},
};

type Results = Result<c_int, c_int>;
#[cfg(not(windows))]
type Time = c_long;
#[cfg(windows)]
type Time = i64;

// Both localtime_r and strftime use the two trailing POSIX extensions.
#[derive(Default)]
#[repr(C)]
struct Tm {
    sec: c_int,
    min: c_int,
    hour: c_int,
    mday: c_int,
    mon: c_int,
    year: c_int,
    wday: c_int,
    yday: c_int,
    isdst: c_int,
    gmtoff: c_long,
    zone: *const c_char,
}

unsafe extern "C" {
    #[cfg_attr(target_os = "macos", link_name = "__error")]
    #[cfg_attr(windows, link_name = "_errno")]
    #[cfg_attr(not(any(windows, target_os = "macos")), link_name = "__errno_location")]
    fn errno_location() -> *mut c_int;
    fn strerror(code: c_int) -> *const c_char;
    fn system(cmd: *const c_char) -> c_int;
    fn exit(status: c_int) -> !;
    fn remove(name: *const c_char) -> c_int;
    fn rename(from: *const c_char, to: *const c_char) -> c_int;
    #[cfg_attr(all(target_os = "linux", target_env = "gnu"), link_name = "mkstemp64")]
    #[cfg(not(windows))]
    fn mkstemp(template: *mut c_char) -> c_int;
    #[cfg(not(windows))]
    fn close(fd: c_int) -> c_int;
    fn getenv(name: *const c_char) -> *const c_char;
    fn setlocale(category: c_int, locale: *const c_char) -> *const c_char;
    fn clock() -> c_long;
    #[cfg_attr(windows, link_name = "_time64")]
    fn time(out: *mut Time) -> Time;
    #[cfg_attr(windows, link_name = "_difftime64")]
    fn difftime(a: Time, b: Time) -> f64;
    #[cfg_attr(windows, link_name = "_mktime64")]
    fn mktime(tm: *mut Tm) -> Time;
    #[cfg(not(windows))]
    fn gmtime_r(t: *const Time, tm: *mut Tm) -> *mut Tm;
    #[cfg(not(windows))]
    fn localtime_r(t: *const Time, tm: *mut Tm) -> *mut Tm;
    fn strftime(out: *mut c_char, len: usize, fmt: *const c_char, tm: *const Tm) -> usize;
}

#[cfg(windows)]
unsafe fn gmtime_r(t: *const Time, tm: *mut Tm) -> *mut Tm {
    unsafe extern "C" {
        fn _gmtime64_s(tm: *mut Tm, t: *const Time) -> c_int;
    }
    if unsafe { _gmtime64_s(tm, t) } == 0 {
        tm
    } else {
        std::ptr::null_mut()
    }
}

#[cfg(windows)]
unsafe fn localtime_r(t: *const Time, tm: *mut Tm) -> *mut Tm {
    unsafe extern "C" {
        fn _localtime64_s(tm: *mut Tm, t: *const Time) -> c_int;
    }
    if unsafe { _localtime64_s(tm, t) } == 0 {
        tm
    } else {
        std::ptr::null_mut()
    }
}

pub(crate) fn errno() -> c_int {
    unsafe { *errno_location() }
}

pub(crate) fn clear_errno() {
    unsafe { *errno_location() = 0 }
}

fn push_bytes(s: &mut lua_State, bytes: &[u8]) -> Results {
    let v = s.api_string(bytes).ok_or_else(|| memory(s))?;
    s.push(v);
    s.luaC_checkGC();
    Ok(1)
}

unsafe fn push_string(s: &mut lua_State, ptr: *const c_char) -> Results {
    if ptr.is_null() {
        s.push(TValue::NIL);
        Ok(1)
    } else {
        push_bytes(s, unsafe { CStr::from_ptr(ptr) }.to_bytes())
    }
}

// Short diagnostic messages stay on the stack. Larger ones grow through
// lua_Alloc, including the temporary storage on failure.
struct Buffer {
    alloc: Allocator,
    small: [u8; 256],
    large: Vector<u8>,
    len: usize,
}

impl Buffer {
    fn new(s: &lua_State) -> Self {
        Self {
            alloc: s.alloc,
            small: [0; 256],
            large: Vector::default(),
            len: 0,
        }
    }

    fn bytes(&self) -> &[u8] {
        if self.large.is_empty() {
            &self.small[..self.len]
        } else {
            &self.large[..self.len]
        }
    }

    fn append(&mut self, bytes: &[u8]) -> Option<()> {
        let end = self.len.checked_add(bytes.len())?;
        if end <= self.small.len() {
            self.small[self.len..end].copy_from_slice(bytes);
        } else {
            if end > self.large.len() {
                let cap = end.max(self.large.len().max(self.small.len()).saturating_mul(2));
                let mut next = Vector::allocate(self.alloc, cap, 0)?;
                next[..self.len].copy_from_slice(self.bytes());
                self.large.release(self.alloc);
                self.large = next;
            }
            self.large[self.len..end].copy_from_slice(bytes);
        }
        self.len = end;
        Some(())
    }
}

impl Drop for Buffer {
    fn drop(&mut self) {
        self.large.release(self.alloc);
    }
}

/// The caller captures errno immediately after the operation, before any
/// allocation or other host callback can change it.
pub(crate) fn file_result(
    s: &mut lua_State,
    ok: bool,
    name: Option<&CStr>,
    errno: c_int,
) -> Results {
    if ok {
        s.push(TValue::boolean(true));
        return Ok(1);
    }
    let mut msg = Buffer::new(s);
    if let Some(path) = name {
        msg.append(path.to_bytes()).ok_or_else(|| memory(s))?;
        msg.append(b": ").ok_or_else(|| memory(s))?;
    }
    let reason: &[u8] = if errno == 0 {
        b"(no extra info)"
    } else {
        unsafe { CStr::from_ptr(strerror(errno)) }.to_bytes()
    };
    msg.append(reason).ok_or_else(|| memory(s))?;
    s.push(TValue::NIL);
    push_bytes(s, msg.bytes())?;
    s.push(TValue::integer(errno.into()));
    Ok(3)
}

pub(crate) fn exec_result(s: &mut lua_State, status: c_int, errno: c_int) -> Results {
    if status != 0 && errno != 0 {
        return file_result(s, false, None, errno);
    }
    // POSIX wait status on Linux. Stopped/continued processes keep the raw
    // status; the core-dump flag is not part of the terminating signal.
    #[cfg(windows)]
    let (what, code): (&[u8], _) = (b"exit", status);
    #[cfg(not(windows))]
    let (what, code): (&[u8], _) = match status & 0x7f {
        0 => (b"exit", (status >> 8) & 0xff),
        0x7f => (b"exit", status),
        signal => (b"signal", signal),
    };
    s.push(if code == 0 {
        TValue::boolean(true)
    } else {
        TValue::NIL
    });
    push_bytes(s, what)?;
    s.push(TValue::integer(code.into()));
    Ok(3)
}

#[cfg(feature = "c-api")]
#[unsafe(no_mangle)]
unsafe extern "C" fn rs_os_fileresult(
    l: *mut lua_State,
    status: c_int,
    fname: *const c_char,
) -> c_int {
    let l = crate::core::active::resolve(l);
    let code = errno();
    let name = (status == 0 && !fname.is_null()).then(|| unsafe { CStr::from_ptr(fname) });
    file_result(unsafe { &mut *l }, status != 0, name, code).unwrap_or_else(|rc| -rc)
}

#[cfg(feature = "c-api")]
#[unsafe(no_mangle)]
unsafe extern "C" fn rs_os_execresult(l: *mut lua_State, status: c_int) -> c_int {
    let l = crate::core::active::resolve(l);
    let code = errno();
    exec_result(unsafe { &mut *l }, status, code).unwrap_or_else(|rc| -rc)
}

// Each light C function needs a distinct address. Register the C wrappers,
// which raise errors only after the corresponding Rust callback returns.
macro_rules! os_functions {
    ($($op:ident => $name:ident),+ $(,)?) => {
        #[derive(Clone, Copy)]
        enum Op { $($op),+ }

        impl Op {
            fn name(self) -> &'static str {
                match self { $(Self::$op => stringify!($name)),+ }
            }
        }

        #[cfg(not(feature = "c-api"))]
        pub(crate) use callbacks::{$($op),+};
        #[cfg(feature = "c-api")]
        #[allow(improper_ctypes, reason = "C receives opaque lua_State pointers")]
        unsafe extern "C" {
            $(
                #[link_name = concat!("rs_wrap_os_", stringify!($name))]
                fn $op(l: *mut lua_State) -> c_int;
            )+
        }
        const FUNCTIONS: &[(Op, lua_CFunction)] = &[$((Op::$op, $op)),+];

        mod callbacks {
            use super::*;
            $(
                #[cfg_attr(any(feature = "c-api",not(feature = "rust-api")),unsafe(export_name = concat!("rs_os_", stringify!($name))))]
                pub(crate) unsafe extern "C" fn $op(l: *mut lua_State) -> c_int {
                    unsafe { evaluate(l, Op::$op) }.unwrap_or_else(|rc| -rc)
                }
            )+
        }
    }
}

os_functions!(
    Clock => clock, Date => date, Difftime => difftime, Execute => execute,
    Exit => exit, Getenv => getenv, Remove => remove, Rename => rename,
    Setlocale => setlocale, TimeNow => time, Tmpname => tmpname,
);

// The caller can name an OS function through a local, a field or a
// method. Let luaL_argerror resolve that name and the source location.
#[cold]
fn option_error(s: &mut lua_State, arg: c_int, prefix: &[u8], at: usize) -> c_int {
    let mut reason = Buffer::new(s);
    let Some(text) = s.stack_string(arg).and_then(|v| v.as_bytes().get(at..)) else {
        return wrong_type(s, arg, b"string");
    };
    if reason.append(prefix).is_none()
        || reason.append(nul_prefix(text)).is_none()
        || reason.append(b"'").is_none()
    {
        return memory(s);
    }
    argument(s, arg, reason.bytes())
}

fn integer(s: &mut lua_State, arg: c_int) -> Result<i64, c_int> {
    let v = s
        .stack_value(arg)
        .and_then(TValue::numeric)
        .ok_or_else(|| wrong_type(s, arg, b"number"))?;
    v.to_integer()
        .ok_or_else(|| argument(s, arg, b"number has no integer representation"))
}

fn timestamp(s: &mut lua_State, arg: c_int) -> Result<Time, c_int> {
    Time::try_from(integer(s, arg)?).map_err(|_| argument(s, arg, b"time out-of-bounds"))
}

// Like lua_tolstring, anchor a coerced numeric argument in its stack
// slot. The returned bytes remain valid while that argument is rooted.
fn string(s: &mut lua_State, arg: c_int) -> Result<(*const c_char, usize), c_int> {
    let mut v = s.stack_value(arg).unwrap_or(TValue::NIL);
    let mut buf = [0; 64];
    if let Some(n) = v.luaO_tostringbuff(&mut buf) {
        v = s.api_string(&buf[..n]).ok_or_else(|| memory(s))?;
        s.put(s.base + arg as usize - 1, v);
        s.luaC_checkGC();
    }
    let str = v.string().ok_or_else(|| wrong_type(s, arg, b"string"))?;
    Ok(unsafe { (string_view(str).as_ptr().cast(), string_view(str).len()) })
}

fn opt_string(s: &mut lua_State) -> Result<*const c_char, c_int> {
    if absent(s, 1) {
        Ok(null())
    } else {
        Ok(string(s, 1)?.0)
    }
}

fn absent(s: &lua_State, arg: c_int) -> bool {
    s.stack_value(arg).is_none_or(|v| v.tt == LUA_TNIL)
}

// Reading and writing a date table can invoke __index and __newindex.
// Keep the table rooted on the Lua stack and hold no state borrow on reentry.
unsafe fn get_field(l: *mut lua_State, table: TValue, key: &str) -> Result<TValue, c_int> {
    let s = unsafe { &mut *l };
    let field = s.api_string(key.as_bytes()).ok_or_else(|| memory(s))?;
    unsafe { luaV_get(l, table, field) }
}

unsafe fn get_int(
    l: *mut lua_State,
    table: TValue,
    key: &str,
    default: Option<c_int>,
    delta: i64,
) -> Result<c_int, c_int> {
    let value = unsafe { get_field(l, table, key) }?;
    let s = unsafe { &mut *l };
    if value.tt == LUA_TNIL {
        return default
            .ok_or_else(|| error(s, format!("field '{key}' missing in date table").as_bytes()));
    }
    let n = value
        .to_integer()
        .ok_or_else(|| error(s, format!("field '{key}' is not an integer").as_bytes()))?;
    n.checked_sub(delta)
        .and_then(|i| c_int::try_from(i).ok())
        .ok_or_else(|| error(s, format!("field '{key}' is out-of-bound").as_bytes()))
}

unsafe fn set_fields(l: *mut lua_State, table: TValue, tm: &Tm) -> Result<(), c_int> {
    let fields = [
        ("year", i64::from(tm.year) + 1900),
        ("month", i64::from(tm.mon) + 1),
        ("day", tm.mday.into()),
        ("hour", tm.hour.into()),
        ("min", tm.min.into()),
        ("sec", tm.sec.into()),
        ("yday", i64::from(tm.yday) + 1),
        ("wday", i64::from(tm.wday) + 1),
    ];
    for (name, n) in fields {
        let s = unsafe { &mut *l };
        let key = s.api_string(name.as_bytes()).ok_or_else(|| memory(s))?;
        unsafe { luaV_set_mode::<true>(l, table, key, TValue::integer(n)) }?;
    }
    if tm.isdst >= 0 {
        let s = unsafe { &mut *l };
        let key = s.api_string(b"isdst").ok_or_else(|| memory(s))?;
        unsafe { luaV_set_mode::<true>(l, table, key, TValue::boolean(tm.isdst != 0)) }?;
    }
    Ok(())
}

unsafe fn os_time(l: *mut lua_State) -> Results {
    let s = unsafe { &mut *l };
    let stamp = if absent(s, 1) {
        unsafe { time(null_mut()) }
    } else {
        let table = s.slot(s.base);
        if table.table().is_none() {
            return Err(wrong_type(s, 1, b"table"));
        }
        s.set_top(s.base + 1);
        let mut tm = Tm {
            year: unsafe { get_int(l, table, "year", None, 1900) }?,
            mon: unsafe { get_int(l, table, "month", None, 1) }?,
            mday: unsafe { get_int(l, table, "day", None, 0) }?,
            hour: unsafe { get_int(l, table, "hour", Some(12), 0) }?,
            min: unsafe { get_int(l, table, "min", Some(0), 0) }?,
            sec: unsafe { get_int(l, table, "sec", Some(0), 0) }?,
            ..Tm::default()
        };
        let dst = unsafe { get_field(l, table, "isdst") }?;
        tm.isdst = if dst.tt == LUA_TNIL {
            -1
        } else {
            c_int::from(dst.truth())
        };
        let t = unsafe { mktime(&mut tm) };
        // Lua also updates normalized fields before reporting time_t(-1).
        unsafe { set_fields(l, table, &tm) }?;
        t
    };
    let s = unsafe { &mut *l };
    if stamp == -1 {
        return Err(error(
            s,
            b"time result cannot be represented in this installation",
        ));
    }
    s.push(TValue::integer(stamp));
    Ok(1)
}

fn nul_prefix(bytes: &[u8]) -> &[u8] {
    bytes.split(|&b| b == 0).next().unwrap_or_default()
}

fn date_format(s: &lua_State, default: bool) -> Option<&[u8]> {
    if default {
        Some(b"%c")
    } else {
        Some(s.stack_string(1)?.as_bytes())
    }
}

unsafe fn format_date(
    l: *mut lua_State,
    default: bool,
    mut at: usize,
    end: usize,
    tm: &Tm,
) -> Results {
    const ITEM: usize = 250; // SIZETIMEFMT in Lua 5.5
    let fill = |out: &mut lbuffer::Buffer| -> Result<(), c_int> {
        let mut need = 1;
        let mut item = [0u8; ITEM];
        while at < end {
            // Grow only at the same literal or conversion boundary as Lua.
            // A conversion reserves ITEM bytes even for an invalid specifier.
            let mut available = out.reserve(need)?;
            // SAFETY: the active frame roots the format. Reacquire it after
            // each reserve. All appends below fit and cannot reenter Lua.
            let s = unsafe { &mut *l };
            let Some(format) = date_format(s, default).and_then(|v| v.get(..end)) else {
                return Err(wrong_type(s, 1, b"string"));
            };
            while at < end {
                if format[at] != b'%' {
                    if available == 0 {
                        need = 1;
                        break;
                    }
                    let span = &format[at..end.min(at + available)];
                    let n = span.iter().position(|&b| b == b'%').unwrap_or(span.len());
                    out.append(&span[..n])?;
                    at += n;
                    available -= n;
                    continue;
                }
                if available < ITEM {
                    need = ITEM;
                    break;
                }
                at += 1;
                let fmt = &format[at..];
                let width = match fmt {
                    [b'E', next, ..] if b"cCxXyY".contains(next) => 2,
                    [b'O', next, ..] if b"deHImMSuUVwWy".contains(next) => 2,
                    [ch, ..] if b"aAbBcCdDeFgGhHIjmMnprRStTuUVwWxXyYzZ%".contains(ch) => 1,
                    _ => return Err(option_error(s, 1, b"invalid conversion specifier '%", at)),
                };
                let mut spec = [b'%', 0, 0, 0];
                spec[1..=width].copy_from_slice(&fmt[..width]);
                // SAFETY: spec is a valid NUL-terminated conversion, and the
                // output array and the stack-owned time record outlive this call.
                let len =
                    unsafe { strftime(item.as_mut_ptr().cast(), ITEM, spec.as_ptr().cast(), tm) };
                out.append(&item[..len])?;
                at += width;
                available -= len;
            }
        }
        Ok(())
    };
    // SAFETY: this callback owns the top slot, including the temporary
    // to-be-closed box. No state or string borrow survives a callback.
    unsafe { lbuffer::with_buffer(l, fill) }?;
    Ok(1)
}

unsafe fn os_date(l: *mut lua_State) -> Results {
    let s = unsafe { &mut *l };
    let default = absent(s, 1);
    if !default {
        string(s, 1)?;
    }
    let t = if absent(s, 2) {
        unsafe { time(null_mut()) }
    } else {
        timestamp(s, 2)?
    };
    let Some(format) = date_format(s, default) else {
        return Err(wrong_type(s, 1, b"string"));
    };
    let end = format.len();
    let mut tm = Tm::default();
    let (format, result) = if let Some(rest) = format.strip_prefix(b"!") {
        (rest, unsafe { gmtime_r(&t, &mut tm) })
    } else {
        (format, unsafe { localtime_r(&t, &mut tm) })
    };
    if result.is_null() {
        return Err(error(
            s,
            b"date result cannot be represented in this installation",
        ));
    }
    if nul_prefix(format) == b"*t" {
        let table = s.create_table::<true>(0, 9).ok_or_else(|| memory(s))?;
        s.push(table);
        unsafe { set_fields(l, table, &tm) }?;
        unsafe { (*l).luaC_checkGC() };
        Ok(1)
    } else {
        let at = end - format.len();
        unsafe { format_date(l, default, at, end, &tm) }
    }
}

fn os_setlocale(s: &mut lua_State) -> Results {
    // LC_ALL, LC_COLLATE, LC_CTYPE, LC_MONETARY, LC_NUMERIC, LC_TIME.
    #[cfg(not(any(windows, target_os = "macos")))]
    const CATEGORIES: [c_int; 6] = [6, 3, 0, 4, 1, 2];
    #[cfg(any(windows, target_os = "macos"))]
    const CATEGORIES: [c_int; 6] = [0, 1, 2, 3, 4, 5];
    const NAMES: [&[u8]; 6] = [
        b"all",
        b"collate",
        b"ctype",
        b"monetary",
        b"numeric",
        b"time",
    ];
    let locale = opt_string(s)?;
    let category = if absent(s, 2) {
        0
    } else {
        let name = string(s, 2)?.0;
        let name = unsafe { CStr::from_ptr(name) }.to_bytes();
        NAMES
            .iter()
            .position(|&n| n == name)
            .ok_or_else(|| option_error(s, 2, b"invalid option '", 0))?
    };
    unsafe { push_string(s, setlocale(CATEGORIES[category], locale)) }
}

unsafe fn evaluate(l: *mut lua_State, op: Op) -> Results {
    let s = unsafe { &mut *l };
    match op {
        Op::Clock => {
            // POSIX defines CLOCKS_PER_SEC as one million.
            let ticks = if cfg!(windows) { 1_000.0 } else { 1_000_000.0 };
            s.push(TValue::float(unsafe { clock() } as f64 / ticks));
            Ok(1)
        }
        Op::Date => unsafe { os_date(l) },
        Op::TimeNow => unsafe { os_time(l) },
        Op::Difftime => {
            let a = timestamp(s, 1)?;
            let b = timestamp(s, 2)?;
            s.push(TValue::float(unsafe { difftime(a, b) }));
            Ok(1)
        }
        Op::Execute => {
            let command = opt_string(s)?;
            clear_errno();
            let status = unsafe { system(command) };
            let code = errno();
            if command.is_null() {
                s.push(TValue::boolean(status != 0));
                Ok(1)
            } else {
                exec_result(s, status, code)
            }
        }
        Op::Exit => {
            let status = match s.stack_value(1) {
                None => 0,
                Some(v) if v.tt == LUA_TNIL => 0,
                Some(v) if v.tt & 15 == LUA_TBOOLEAN => c_int::from(!v.truth()),
                _ => integer(s, 1)? as c_int,
            };
            if s.stack_value(2).is_some_and(TValue::truth) {
                unsafe { close_state(l) };
            }
            unsafe { exit(status) }
        }
        Op::Getenv => {
            let name = string(s, 1)?.0;
            unsafe { push_string(s, getenv(name)) }
        }
        Op::Remove => {
            let path = string(s, 1)?.0;
            clear_errno();
            let ok = unsafe { remove(path) } == 0;
            let code = errno();
            file_result(s, ok, Some(unsafe { CStr::from_ptr(path) }), code)
        }
        Op::Rename => {
            let from = string(s, 1)?.0;
            let to = string(s, 2)?.0;
            clear_errno();
            let ok = unsafe { rename(from, to) } == 0;
            let code = errno();
            file_result(s, ok, None, code)
        }
        Op::Setlocale => os_setlocale(s),
        #[cfg(windows)]
        Op::Tmpname => {
            // Match the Windows CRT used by Lua: generate a name without creating it.
            unsafe extern "C" {
                fn tmpnam_s(buf: *mut c_char, len: usize) -> c_int;
            }
            let mut name = [0; 260];
            if unsafe { tmpnam_s(name.as_mut_ptr(), name.len()) } != 0 {
                return Err(error(s, b"unable to generate a unique filename"));
            }
            unsafe { push_string(s, name.as_ptr()) }
        }
        #[cfg(not(windows))]
        Op::Tmpname => {
            let mut template = *b"/tmp/lua_XXXXXX\0";
            let fd = unsafe { mkstemp(template.as_mut_ptr().cast()) };
            if fd == -1 {
                return Err(error(s, b"unable to generate a unique filename"));
            }
            unsafe {
                close(fd);
                push_string(s, template.as_ptr().cast())
            }
        }
    }
}

fn register(s: &mut lua_State) -> Option<()> {
    let library = s.create_table::<true>(0, FUNCTIONS.len())?;
    s.push(library);
    let table = library.table()?;
    for &(op, callback) in FUNCTIONS {
        let key = s.api_string(op.name().as_bytes())?;
        let value = s.luaF_newCclosure(callback, 0)?;
        unsafe { (*table).luaH_set(s.alloc, key, value)? };
        s.heap.barrier(key);
        s.heap.barrier(value);
    }
    s.luaC_checkGC();
    Some(())
}

#[cfg_attr(feature = "c-api", unsafe(no_mangle))]
pub(super) unsafe extern "C" fn rs_os_open(l: *mut lua_State) -> c_int {
    let l = crate::core::active::resolve(l);
    let s = unsafe { &mut *l };
    if register(s).is_some() { 1 } else { -memory(s) }
}
