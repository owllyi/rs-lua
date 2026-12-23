//! Auxiliary-library checks and the byte-oriented Lua format language.
//! A C wrapper owns each va_list. Rust returns before C raises any error.
use crate::core::string_view;
use crate::{
    core::{lapi::type_name, lmem::Allocator, lstate::lua_State, ltm::luaV_get},
    defs::lobject::TValue,
    ffi::lua::*,
};
use std::{
    ffi::{CStr, c_char, c_int, c_void},
    ptr,
};

type Str = *const c_char;

// A caller location plus one number and an ordinary diagnostic fit without
// allocating scratch space. Longer results use the state's lua_Alloc.
const INLINE: usize = 60 + 64 + 95;
pub(super) struct Text {
    alloc: Allocator,
    local: [u8; INLINE],
    heap: *mut u8,
    capacity: usize,
    len: usize,
    failed: bool,
}

impl Text {
    pub(super) fn new(s: &lua_State) -> Self {
        Self {
            alloc: s.alloc,
            local: [0; INLINE],
            heap: ptr::null_mut(),
            capacity: INLINE,
            len: 0,
            failed: false,
        }
    }

    fn bytes(&self) -> &[u8] {
        if self.heap.is_null() {
            &self.local[..self.len]
        } else {
            // Only the first len bytes of the host allocation are initialized.
            unsafe { std::slice::from_raw_parts(self.heap, self.len) }
        }
    }

    fn grow(&mut self, extra: usize) -> bool {
        let Some(needed) = self.len.checked_add(extra) else {
            return false;
        };
        self.resize(needed.max(self.capacity.saturating_mul(2)))
    }

    fn resize(&mut self, capacity: usize) -> bool {
        let old = if self.heap.is_null() {
            0
        } else {
            self.capacity
        };
        let p = unsafe { self.alloc.resize(self.heap, old, capacity) };
        if p.is_null() {
            return false;
        }
        if self.heap.is_null() {
            unsafe { ptr::copy_nonoverlapping(self.local.as_ptr(), p, self.len) };
        }
        self.heap = p;
        self.capacity = capacity;
        true
    }

    pub(super) fn add(&mut self, bytes: &[u8]) {
        if self.failed {
            return;
        }
        if bytes.len() > self.capacity - self.len && !self.grow(bytes.len()) {
            self.failed = true;
            return;
        }
        if self.heap.is_null() {
            self.local[self.len..self.len + bytes.len()].copy_from_slice(bytes);
        } else {
            unsafe {
                ptr::copy_nonoverlapping(bytes.as_ptr(), self.heap.add(self.len), bytes.len())
            }
        }
        self.len += bytes.len();
    }

    fn number_bytes(value: TValue, buf: &mut [u8; 64]) -> &[u8] {
        let len = value.luaO_tostringbuff(buf).unwrap_or(0);
        &buf[..len]
    }

    fn number(&mut self, value: TValue) {
        self.add(Self::number_bytes(value, &mut [0; 64]));
    }

    pub(super) fn integer(&mut self, value: c_int) {
        self.number(TValue::integer(value.into()));
    }

    fn pointer_bytes(value: *mut c_void, buf: &mut [u8; 64]) -> Option<&[u8]> {
        unsafe extern "C" {
            fn snprintf(buf: *mut c_char, len: usize, fmt: Str, ...) -> c_int;
        }
        let len = unsafe { snprintf(buf.as_mut_ptr().cast(), buf.len(), c"%p".as_ptr(), value) };
        buf.get(..len as usize)
    }

    pub(super) fn pointer(&mut self, value: *mut c_void) {
        if let Some(bytes) = Self::pointer_bytes(value, &mut [0; 64]) {
            self.add(bytes);
        } else {
            self.failed = true;
        }
    }

    #[cfg(feature = "c-api")]
    fn utf8_bytes(mut code: u32, buf: &mut [u8; 64]) -> &[u8] {
        // Lua's extended UTF-8 includes non-scalar values through 31 bits.
        if code < 128 {
            buf[0] = code as u8;
            return &buf[..1];
        }
        let mut pos = buf.len();
        let mut mask = 63;
        loop {
            pos -= 1;
            buf[pos] = 0x80 | (code as u8 & 63);
            code >>= 6;
            mask >>= 1;
            if code <= mask {
                break;
            }
        }
        buf[pos - 1] = ((!mask << 1) | code) as u8;
        &buf[pos - 1..]
    }

    pub(super) fn location(&mut self, s: &lua_State, level: c_int) {
        if let Some((name, line)) = s.caller_location(level) {
            let end = name.iter().position(|&b| b == 0).unwrap_or(name.len());
            self.add(&name[..end]);
            self.add(b":");
            self.integer(line);
            self.add(b": ");
        }
    }

    // Require stable format and argument bytes throughout construction.
    // Other Text users may still be walking unrooted Lua data.
    pub(super) fn add_format(&mut self, s: &mut lua_State, bytes: &[u8]) {
        if self.failed {
            return;
        }
        if bytes.len() > self.capacity - self.len {
            // Lua's BuffFS adds the whole fragment to the previous capacity.
            // Retry that resize alone, never the conversion or va_list read.
            let Some(capacity) = self
                .capacity
                .checked_add(bytes.len())
                .filter(|&n| n <= isize::MAX as usize)
            else {
                self.failed = true;
                return;
            };
            if s.try_alloc(|_| self.resize(capacity).then_some(()))
                .is_none()
            {
                self.failed = true;
                return;
            }
        }
        self.add(bytes);
    }

    // The C API requires each variadic argument to have the promoted type
    // specified for its conversion. No host-controlled string reaches printf.
    #[cfg(feature = "c-api")]
    unsafe fn format(&mut self, s: &mut lua_State, mut fmt: &[u8], args: &mut VaList<'_>) {
        let mut buf = [0; 64];
        while let Some(at) = fmt.iter().position(|&b| b == b'%') {
            let Some(&spec) = fmt.get(at + 1) else {
                break;
            };
            self.add_format(s, &fmt[..at]);
            if self.failed {
                return;
            }
            let part = unsafe {
                match spec {
                    b'%' => &b"%"[..],
                    b's' => c_string(args.next_arg::<Str>()),
                    b'c' => {
                        buf[0] = args.next_arg::<c_int>() as u8;
                        &buf[..1]
                    }
                    b'd' => Self::number_bytes(
                        TValue::integer(args.next_arg::<c_int>().into()),
                        &mut buf,
                    ),
                    b'I' => Self::number_bytes(
                        TValue::integer(args.next_arg::<lua_Integer>()),
                        &mut buf,
                    ),
                    b'f' => {
                        Self::number_bytes(TValue::float(args.next_arg::<lua_Number>()), &mut buf)
                    }
                    b'U' => Self::utf8_bytes(args.next_arg::<c_ulong>() as u32, &mut buf),
                    b'p' => {
                        let Some(bytes) =
                            Self::pointer_bytes(args.next_arg::<*mut c_void>(), &mut buf)
                        else {
                            self.failed = true;
                            return;
                        };
                        bytes
                    }
                    _ => &fmt[at..at + 2],
                }
            };
            self.add_format(s, part);
            fmt = &fmt[at + 2..];
        }
        self.add_format(s, fmt);
    }

    // The 5.5.1 protected formatter returns NULL without advancing the
    // top on allocation failure. Throwing entry points add the error object.
    pub(super) fn push(self, s: &mut lua_State) -> Str {
        if self.failed || !s.reserve(1) {
            return ptr::null();
        }
        // The bytes belong to this formatter, independent of Lua's stack
        // and collector. Retrying string allocation cannot replay formatting.
        let Some(value) = s.api_string(self.bytes()) else {
            return ptr::null();
        };
        drop(self); // release scratch space before regular GC can run finalizers
        crate::core::lapi::push_string_result(s, value)
    }

    pub(super) fn raise(self, s: &mut lua_State) -> c_int {
        if self.push(s).is_null() {
            fail_memory(s)
        } else {
            LUA_ERRRUN
        }
    }
}

impl Drop for Text {
    fn drop(&mut self) {
        if !self.heap.is_null() {
            unsafe { self.alloc.resize(self.heap, self.capacity, 0) };
        }
    }
}

// Non-variadic equivalent of luaL_error for Rust standard-library callbacks.
#[cold]
pub(super) fn error(s: &mut lua_State, message: &[u8]) -> c_int {
    let mut location = Text::new(s);
    location.location(s, 1);
    let mut text = Text::new(s);
    text.add(message);
    finish_error(s, location, text, None)
}

// luaL_error formats into two stack values, then calls lua_concat. Copy
// diagnostic bytes before either push can move the stack or run finalizers.
#[cold]
fn finish_error(s: &mut lua_State, location: Text, text: Text, reason: Option<usize>) -> c_int {
    if location.push(s).is_null() {
        return fail_memory(s);
    }
    if text.push(s).is_null() {
        // lua_pushvfstring returns NULL without advancing the top. A
        // preceding luaL_typeerror has already pushed its explanation,
        // leaving (reason, location) for lua_concat even on this path.
        // Never borrow an unrelated argument as an implicit operand.
        if reason.is_none_or(|index| index + 2 != s.top || s.slot(index).string().is_none()) {
            return fail_memory(s);
        }
        s.luaC_checkGC();
    }
    let start = s.top - 2;
    // SAFETY: both operands are rooted strings. No slot address or
    // formatter borrow crosses the concatenation or its GC checkpoint.
    unsafe { crate::core::lvm::runtime::luaV_concat(s, start, 2) }
        .err()
        .unwrap_or(LUA_ERRRUN)
}

#[cold]
pub(super) fn fail_memory(s: &mut lua_State) -> c_int {
    if s.reserve(1) {
        s.push(s.heap.memerrmsg);
    } else if s.top > s.base {
        // No spare slot on an exhausted stack, as in hook error dispatch.
        s.put(s.top - 1, s.heap.memerrmsg);
    }
    LUA_ERRMEM
}

#[cfg(feature = "c-api")]
#[unsafe(no_mangle)]
unsafe extern "C" fn rs_aux_memory(l: *mut lua_State) -> c_int {
    let l = crate::core::active::resolve(l);
    fail_memory(unsafe { &mut *l })
}

unsafe fn c_string<'a>(p: Str) -> &'a [u8] {
    if p.is_null() {
        b"(null)"
    } else {
        unsafe { CStr::from_ptr(p) }.to_bytes()
    }
}

#[cfg(feature = "c-api")]
#[unsafe(no_mangle)]
unsafe extern "C" fn rs_aux_format(
    l: *mut lua_State,
    fmt: Str,
    args: &mut VaList<'_>,
    prefix: bool,
) -> Str {
    let l = crate::core::active::resolve(l);
    let s = unsafe { &mut *l };
    let mut text = Text::new(s);
    if prefix {
        text.location(s, 1);
    }
    unsafe { text.format(s, c_string(fmt), args) };
    text.push(s)
}

#[cfg(feature = "c-api")]
#[unsafe(no_mangle)]
unsafe extern "C" fn rs_aux_where(l: *mut lua_State, level: c_int) -> c_int {
    let l = crate::core::active::resolve(l);
    push_where(unsafe { &mut *l }, level)
}

pub(super) fn push_where(s: &mut lua_State, level: c_int) -> c_int {
    let mut text = Text::new(s);
    text.location(s, level);
    if text.push(s).is_null() {
        fail_memory(s)
    } else {
        LUA_OK
    }
}

#[cfg(feature = "c-api")]
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn rs_aux_checkstack(
    l: *mut lua_State,
    n: c_int,
    message: Str,
) -> c_int {
    let l = crate::core::active::resolve(l);
    unsafe { rs_aux_checkstack_impl(l, n, message) }
}

pub(crate) unsafe fn rs_aux_checkstack_impl(l: *mut lua_State, n: c_int, message: Str) -> c_int {
    let s = unsafe { &mut *l };
    if n >= 0 && s.api_reserve(n as usize) {
        return LUA_OK;
    }
    let mut text = Text::new(s);
    text.location(s, 1);
    text.add(b"stack overflow");
    if !message.is_null() {
        text.add(b" (");
        text.add(unsafe { c_string(message) });
        text.add(b")");
    }
    text.raise(s)
}

#[cfg(feature = "c-api")]
#[unsafe(no_mangle)]
unsafe extern "C" fn rs_aux_checkversion(
    l: *mut lua_State,
    version: lua_Number,
    sizes: usize,
) -> c_int {
    let l = crate::core::active::resolve(l);
    let s = unsafe { &mut *l };
    let core = lua_Number::from(LUA_VERSION_NUM);
    let expected = size_of::<lua_Integer>() * 16 + size_of::<lua_Number>();
    if sizes == expected && version == core {
        return LUA_OK;
    }
    let mut text = Text::new(s);
    text.location(s, 1);
    if sizes != expected {
        text.add(b"core and library have incompatible numeric types");
    } else {
        text.add(b"version mismatch: app. needs ");
        text.number(TValue::float(version));
        text.add(b", Lua core provides ");
        text.number(TValue::float(core));
    }
    text.raise(s)
}

// Follow exactly the two levels searched by lauxlib: loaded entries and
// their fields. Only the lookup of _LOADED itself can invoke a metamethod.
fn find_field(table: TValue, function: TValue, nested: bool) -> Option<(TValue, Option<TValue>)> {
    let table = table.table()?;
    let mut key = TValue::NIL;
    while let Some((k, v)) = unsafe { (*table).luaH_next(key) }.ok()? {
        key = k;
        if k.string().is_none() {
            continue;
        }
        if v.raw_equal(function) {
            return Some((k, None));
        }
        if nested && let Some((field, _)) = find_field(v, function, false) {
            return Some((k, Some(field)));
        }
    }
    None
}

/// Add the prefix and the exported name only when the function is found.
/// Tracebacks and argument diagnostics have different unnamed fallbacks.
pub(super) unsafe fn loaded_name(
    l: *mut lua_State,
    function: TValue,
    text: &mut Text,
    prefix: &[u8],
) -> Result<bool, c_int> {
    let s = unsafe { &mut *l };
    let registry = s.registry;
    let Some(key) = s.api_string(b"_LOADED") else {
        return Err(fail_memory(s));
    };
    // A registry __index callback can move the stack or collect garbage.
    // No stack reference survives the call. Read the result before any GC.
    let loaded = unsafe { luaV_get(l, registry, key)? };
    let Some((first, second)) = find_field(loaded, function, true) else {
        return Ok(false);
    };
    text.add(prefix);
    let name = first.string().unwrap();
    let first = unsafe { c_string(string_view(name).as_ptr().cast()) };
    let complete = first.len() == unsafe { string_view(name).len() };
    let global = complete && first == b"_G" && second.is_some();
    if !global {
        text.add(first.strip_prefix(b"_G.").unwrap_or(first));
    }
    // A NUL in the module name hides the separator and the entire field.
    if complete && let Some(field) = second {
        if !global {
            text.add(b".");
        }
        text.add(unsafe { c_string(string_view(field.string().unwrap()).as_ptr().cast()) });
    }
    Ok(true)
}

// Each helper returns a status with the error object on the stack. Callers
// pass stable diagnostic bytes: the fallback name lookup may re-enter Lua.
#[cold]
pub(crate) unsafe fn arg_error(l: *mut lua_State, arg: c_int, reason: &[u8]) -> c_int {
    // SAFETY: raw callers supply the current, exclusively accessible state.
    argument(unsafe { &mut *l }, arg, reason)
}

#[cold]
pub(super) fn argument(s: &mut lua_State, arg: c_int, reason: &[u8]) -> c_int {
    argument_with_reason(s, arg, reason, None)
}

#[cold]
fn argument_with_reason(
    s: &mut lua_State,
    mut arg: c_int,
    reason: &[u8],
    reason_slot: Option<usize>,
) -> c_int {
    let mut location = Text::new(s);
    location.location(s, 1);
    let mut text = Text::new(s);
    let frame = s.calls.frame();
    if frame.base() == 0 {
        text.add(b"bad argument #");
        text.integer(arg);
    } else {
        let active = s.active_name();
        let extra = c_int::from(frame.extraargs);
        let is_extra = arg <= extra;
        let method = !is_extra && active.is_some_and(|(kind, _)| kind == c"method");
        if !is_extra {
            arg -= extra + c_int::from(method);
        }
        let self_error = method && arg == 0;
        if self_error {
            text.add(b"calling '");
        } else {
            text.add(if is_extra {
                b"bad extra argument #"
            } else {
                b"bad argument #"
            });
            text.integer(arg);
            text.add(b" to '");
        }
        if let Some((_, name)) = active {
            text.add(name.to_bytes());
        } else {
            let function = s.slot(frame.base() - 1);
            // SAFETY: the current frame roots the function. Pass a fresh
            // reborrow and retain no stack references across registry lookup.
            match unsafe { loaded_name(s, function, &mut text, b"") } {
                Ok(true) => (),
                Ok(false) => text.add(b"?"),
                Err(status) => return status,
            }
        }
        text.add(if self_error { b"' on bad self" } else { b"'" });
    }
    text.add(b" (");
    text.add(reason);
    text.add(b")");
    finish_error(s, location, text, reason_slot)
}

fn tag(value: Option<TValue>) -> c_int {
    value.map_or(LUA_TNONE, |v| c_int::from(v.tt & 15))
}

#[cold]
pub(crate) unsafe fn type_error(l: *mut lua_State, arg: c_int, expected: &[u8]) -> c_int {
    // SAFETY: raw callers supply the current, exclusively accessible state.
    wrong_type(unsafe { &mut *l }, arg, expected)
}

#[cold]
pub(super) fn wrong_type(s: &mut lua_State, arg: c_int, expected: &[u8]) -> c_int {
    let v = s.value(arg);
    let mut text = Text::new(s);
    text.add(expected);
    text.add(b" expected, got ");
    let name = if let Some(mt) = s.metatable(v.unwrap_or(TValue::NIL)).table() {
        let Some(key) = s.api_string(b"__name") else {
            return fail_memory(s);
        };
        // SAFETY: the argument or its type roots the metatable. The
        // static key survives a retry and collection does not move tables.
        let meta = unsafe { (*mt).luaH_getshort(key) };
        // luaL_getmetafield leaves every non-nil result on the stack,
        // even if it does not supply a string type name.
        if meta.tt != LUA_TNIL {
            if !s.reserve(1) {
                return fail_memory(s);
            }
            s.push(meta);
        }
        meta.string()
    } else {
        None
    };
    text.add(if let Some(name) = name {
        // SAFETY: Lua strings have a trailing NUL. Copy into owned text
        // before the diagnostic can re-enter Lua.
        unsafe { c_string(string_view(name).as_ptr().cast()) }
    } else if tag(v) == c_int::from(LUA_TLIGHTUSERDATA) {
        b"light userdata"
    } else {
        type_name(tag(v)).to_bytes()
    });
    if text.failed || !s.reserve(1) {
        return fail_memory(s);
    }
    // luaL_typeerror pushes its formatted explanation before looking
    // up the argument name. Keep the original bytes across re-entry.
    let Some(reason) = s.api_string(text.bytes()) else {
        return fail_memory(s);
    };
    let reason_slot = s.top;
    s.push(reason);
    s.luaC_checkGC();
    argument_with_reason(s, arg, text.bytes(), Some(reason_slot))
}

#[cfg(feature = "c-api")]
#[unsafe(no_mangle)]
unsafe extern "C" fn rs_aux_argerror(l: *mut lua_State, arg: c_int, reason: Str) -> c_int {
    let l = crate::core::active::resolve(l);
    let s = unsafe { &mut *l };
    let mut text = Text::new(s);
    text.add(unsafe { c_string(reason) });
    if text.failed {
        return fail_memory(s);
    }
    argument(s, arg, text.bytes())
}

#[cfg(feature = "c-api")]
#[unsafe(no_mangle)]
unsafe extern "C" fn rs_aux_typeerror(l: *mut lua_State, arg: c_int, expected: Str) -> c_int {
    let l = crate::core::active::resolve(l);
    unsafe { type_error(l, arg, c_string(expected)) }
}

#[cfg(feature = "c-api")]
#[unsafe(no_mangle)]
unsafe extern "C" fn rs_aux_checktype(l: *mut lua_State, arg: c_int, ty: c_int) -> c_int {
    let l = crate::core::active::resolve(l);
    let s = unsafe { &mut *l };
    if tag(s.value(arg)) != ty {
        return wrong_type(s, arg, type_name(ty).to_bytes());
    }
    LUA_OK
}

#[cfg(feature = "c-api")]
#[unsafe(no_mangle)]
unsafe extern "C" fn rs_aux_checkany(l: *mut lua_State, arg: c_int) -> c_int {
    let l = crate::core::active::resolve(l);
    let s = unsafe { &mut *l };
    if s.value(arg).is_none() {
        return argument(s, arg, b"value expected");
    }
    LUA_OK
}

fn none_or_nil(v: Option<TValue>) -> bool {
    v.is_none_or(|v| v.tt == LUA_TNIL)
}

#[cfg(feature = "c-api")]
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn rs_aux_integer(
    l: *mut lua_State,
    arg: c_int,
    optional: bool,
    default: lua_Integer,
    out: *mut lua_Integer,
) -> c_int {
    let l = crate::core::active::resolve(l);
    unsafe { rs_aux_integer_impl(l, arg, optional, default, out) }
}

pub(super) unsafe fn rs_aux_integer_impl(
    l: *mut lua_State,
    arg: c_int,
    optional: bool,
    default: lua_Integer,
    out: *mut lua_Integer,
) -> c_int {
    // SAFETY: the auxiliary C entry has exclusive access to a live state.
    let s = unsafe { &mut *l };
    let v = s.value(arg);
    let value = if optional && none_or_nil(v) {
        default
    } else if let Some(n) = v.and_then(TValue::numeric) {
        let Some(i) = n.to_integer() else {
            return argument(s, arg, b"number has no integer representation");
        };
        i
    } else {
        return wrong_type(s, arg, b"number");
    };
    // SAFETY: the C shim supplies writable storage, used only on success.
    unsafe { out.write(value) };
    LUA_OK
}

#[cfg(feature = "c-api")]
#[unsafe(no_mangle)]
unsafe extern "C" fn rs_aux_number(
    l: *mut lua_State,
    arg: c_int,
    optional: bool,
    default: lua_Number,
    out: *mut lua_Number,
) -> c_int {
    let l = crate::core::active::resolve(l);
    // SAFETY: the auxiliary C entry has exclusive access to a live state.
    let s = unsafe { &mut *l };
    let v = s.value(arg);
    let value = if optional && none_or_nil(v) {
        default
    } else if let Some(n) = v.and_then(TValue::numeric).and_then(TValue::number) {
        n
    } else {
        return wrong_type(s, arg, b"number");
    };
    // SAFETY: the C shim supplies writable storage, used only on success.
    unsafe { out.write(value) };
    LUA_OK
}

// The non-throwing core entry point also converts numeric stack slots and
// C upvalues in place, including the write barrier for a C closure.
use crate::core::lapi::rs_tolstring_impl;

unsafe fn check_string(
    l: *mut lua_State,
    arg: c_int,
    optional: bool,
    default: Str,
    len: *mut usize,
) -> Result<Str, c_int> {
    if optional && none_or_nil(unsafe { (*l).value(arg) }) {
        if !len.is_null() {
            let n = if default.is_null() {
                0
            } else {
                unsafe { c_string(default) }.len()
            };
            unsafe { len.write(n) };
        }
        return Ok(default);
    }
    let mut status = LUA_OK;
    let s = unsafe { rs_tolstring_impl(l.cast(), arg, len, &mut status) };
    if status != LUA_OK {
        return Err(status);
    }
    if s.is_null() {
        return Err(unsafe { type_error(l, arg, b"string") });
    }
    Ok(s)
}

#[cfg(feature = "c-api")]
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn rs_aux_string(
    l: *mut lua_State,
    arg: c_int,
    optional: bool,
    default: Str,
    len: *mut usize,
    out: *mut Str,
) -> c_int {
    let l = crate::core::active::resolve(l);
    unsafe { rs_aux_string_impl(l, arg, optional, default, len, out) }
}

pub(crate) unsafe fn rs_aux_string_impl(
    l: *mut lua_State,
    arg: c_int,
    optional: bool,
    default: Str,
    len: *mut usize,
    out: *mut Str,
) -> c_int {
    match unsafe { check_string(l, arg, optional, default, len) } {
        Ok(s) => {
            unsafe { out.write(s) };
            LUA_OK
        }
        Err(status) => status,
    }
}

#[cfg(feature = "c-api")]
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn rs_aux_checkoption(
    l: *mut lua_State,
    arg: c_int,
    default: Str,
    options: *const Str,
    out: *mut c_int,
) -> c_int {
    let l = crate::core::active::resolve(l);
    unsafe { rs_aux_checkoption_impl(l, arg, default, options, out) }
}

pub(super) unsafe fn rs_aux_checkoption_impl(
    l: *mut lua_State,
    arg: c_int,
    default: Str,
    options: *const Str,
    out: *mut c_int,
) -> c_int {
    let choice = match unsafe { check_string(l, arg, !default.is_null(), default, ptr::null_mut()) }
    {
        Ok(s) => unsafe { c_string(s) },
        Err(status) => return status,
    };
    for i in 0..=c_int::MAX {
        let option = unsafe { *options.add(i as usize) };
        if option.is_null() {
            break;
        }
        if choice == unsafe { c_string(option) } {
            unsafe { out.write(i) };
            return LUA_OK;
        }
    }
    let s = unsafe { &mut *l };
    let mut text = Text::new(s);
    text.add(b"invalid option '");
    text.add(choice);
    text.add(b"'");
    if text.failed {
        return fail_memory(s);
    }
    argument(s, arg, text.bytes())
}

#[cfg(feature = "c-api")]
use std::ffi::{VaList, c_ulong};
