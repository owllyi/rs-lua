//! Lua strings are byte sequences, including embedded NULs. All argument
//! strings stay rooted in the active C frame, even when the stack moves.
use super::{
    lbuffer::with_buffer,
    lcheck::{argument, error, wrong_type},
};
use crate::core::string_view;
use crate::{
    core::{
        lapi::type_name,
        lmem::{Allocator, Vector},
        lobject::luaO_rawarith,
        lstate::lua_State,
        ltm::{TM_ADD, TM_UNM, luaT_callTM},
        lvm::runtime::memory,
    },
    defs::{lobject::TValue, lopcodes::*},
    ffi::lua::*,
};
use std::ffi::c_int;

type Results = Result<c_int, c_int>;

// Each Lua function has a stable C address. Keep registration by symbol
// independent of the order of declarations in src/c_api/shim/string.inc.
macro_rules! functions {
    ($($op:ident => $name:ident),+ $(,)?) => {
        #[derive(Clone, Copy, PartialEq)]
        enum Op { $($op),+ }

        impl Op {
            fn name(self) -> &'static str {
                match self { $(Self::$op => stringify!($name)),+ }
            }
        }

        #[cfg(not(feature = "c-api"))]
        pub(crate) use callbacks::{$($op),+};
        #[cfg(feature = "c-api")]
        #[allow(improper_ctypes, reason = "C receives only an opaque lua_State pointer")]
        unsafe extern "C" {
            $(
                #[link_name = concat!("rs_wrap_string_", stringify!($name))]
                fn $op(l: *mut lua_State) -> c_int;
            )+
        }
        const FUNCTIONS: &[(Op, lua_CFunction)] = &[$((Op::$op, $op)),+];

        #[cfg(all(feature = "rust-api", feature = "c-api"))]
        pub(super) const BODIES: &[super::builtin::Entry] = &[
            $(($op, |l| unsafe { evaluate(l, Op::$op) }),)+
            pattern::NEXT,
        ];

        mod callbacks {
            use super::*;
            $(
                #[cfg_attr(any(feature = "c-api",not(feature = "rust-api")),unsafe(export_name = concat!("rs_string_", stringify!($name))))]
                pub(crate) unsafe extern "C" fn $op(l: *mut lua_State) -> c_int {
                    unsafe { evaluate(l, Op::$op) }.unwrap_or_else(|rc| -rc)
                }
            )+
        }
    }
}

functions!(
    Byte => byte, Char => char, Dump => dump, Find => find, Format => format,
    Match => match, Gmatch => gmatch, Gsub => gsub,
    Len => len, Lower => lower, Rep => rep, Reverse => reverse,
    Sub => sub, Upper => upper, Pack => pack, Packsize => packsize, Unpack => unpack,
    Add => __add, Subtract => __sub, Multiply => __mul, Mod => __mod,
    Pow => __pow, Div => __div, IDiv => __idiv, Unm => __unm,
);

impl Op {
    #[cold]
    fn arg_error(self, s: &mut lua_State, idx: c_int, reason: &str) -> c_int {
        argument(s, idx, reason.as_bytes())
    }

    #[cold]
    fn type_error(self, s: &mut lua_State, idx: c_int, expected: &str) -> c_int {
        wrong_type(s, idx, expected.as_bytes())
    }

    fn number(self, s: &mut lua_State, idx: c_int) -> Result<f64, c_int> {
        s.stack_value(idx)
            .and_then(TValue::numeric)
            .and_then(TValue::number)
            .ok_or_else(|| self.type_error(s, idx, "number"))
    }

    fn integer(self, s: &mut lua_State, idx: c_int) -> Result<i64, c_int> {
        let n = s
            .stack_value(idx)
            .and_then(TValue::numeric)
            .ok_or_else(|| self.type_error(s, idx, "number"))?;
        n.to_integer()
            .ok_or_else(|| self.arg_error(s, idx, "number has no integer representation"))
    }

    fn optional(self, s: &mut lua_State, idx: c_int, default: i64) -> Result<i64, c_int> {
        if s.stack_value(idx).is_none_or(|v| v.tt == LUA_TNIL) {
            Ok(default)
        } else {
            self.integer(s, idx)
        }
    }

    fn text(self, s: &mut lua_State, idx: c_int) -> Result<Text, c_int> {
        let mut v = s.stack_value(idx).unwrap_or(TValue::NIL);
        let mut buf = [0; 64];
        if let Some(n) = v.luaO_tostringbuff(&mut buf) {
            v = s.api_string(&buf[..n]).ok_or_else(|| memory(s))?;
            s.put(s.base + idx as usize - 1, v);
            s.luaC_checkGC();
        }
        if v.string().is_none() {
            return Err(self.type_error(s, idx, "string"));
        }
        Ok(Text(v))
    }

    fn arithmetic(self) -> Option<u8> {
        Some(match self {
            Op::Add => OP_ADD,
            Op::Subtract => OP_SUB,
            Op::Multiply => OP_MUL,
            Op::Mod => OP_MOD,
            Op::Pow => OP_POW,
            Op::Div => OP_DIV,
            Op::IDiv => OP_IDIV,
            Op::Unm => OP_UNM,
            _ => return None,
        })
    }
}

// A non-owning view used only while its Lua argument is on the stack.
// Strings never move when the host allocator relocates a stack slot.
struct Text(TValue);

impl Text {
    fn bytes(&self) -> &[u8] {
        let p = self.0.string().expect("checked string");
        unsafe { string_view(p).as_bytes() }
    }
}

fn push_bytes(s: &mut lua_State, bytes: &[u8]) -> Results {
    let v = s.api_string(bytes).ok_or_else(|| memory(s))?;
    s.push(v);
    s.luaC_checkGC();
    Ok(1)
}

const SMALL: usize = 128;

// A short result needs no separate allocation. A longer one uses lua_Alloc
// and is released on every normal or error return through the C boundary.
struct Buffer {
    alloc: Allocator,
    local: [u8; SMALL],
    storage: Vector<u8>,
    used: usize,
}

impl Buffer {
    fn new(s: &mut lua_State, size: usize) -> Result<Self, c_int> {
        let storage = if size <= SMALL {
            Vector::default()
        } else {
            s.vector(size, 0).ok_or_else(|| memory(s))?
        };
        Ok(Self {
            alloc: s.alloc,
            local: [0; SMALL],
            storage,
            used: 0,
        })
    }

    fn contents(&self) -> &[u8] {
        if self.storage.is_empty() {
            &self.local[..self.used]
        } else {
            &self.storage[..self.used]
        }
    }

    fn append(&mut self, s: &mut lua_State, bytes: &[u8]) -> Result<(), c_int> {
        self.extend(s, bytes.len())?.copy_from_slice(bytes);
        Ok(())
    }

    fn extend(&mut self, s: &mut lua_State, len: usize) -> Result<&mut [u8], c_int> {
        let start = self.used;
        let needed = start
            .checked_add(len)
            .filter(|&n| n <= isize::MAX as usize)
            .ok_or_else(|| error(s, b"resulting string too large"))?;
        let current = self.data().len();
        if needed > current {
            let cap = current
                .saturating_mul(2)
                .min(isize::MAX as usize)
                .max(needed);
            let mut storage = s
                .try_alloc(|_| Vector::allocate(self.alloc, cap, 0))
                .ok_or_else(|| memory(s))?;
            storage[..start].copy_from_slice(self.contents());
            self.storage.release(self.alloc);
            self.storage = storage;
        }
        self.used = needed;
        Ok(&mut self.data()[start..needed])
    }

    fn data(&mut self) -> &mut [u8] {
        if self.storage.is_empty() {
            &mut self.local
        } else {
            &mut self.storage
        }
    }
}

impl Drop for Buffer {
    fn drop(&mut self) {
        self.storage.release(self.alloc);
    }
}

fn initial(n: i64, len: usize) -> usize {
    // Return a zero-based offset. Avoid negating math.mininteger.
    if n > 0 {
        (n - 1) as usize
    } else if n == 0 {
        0
    } else {
        (len as i64 + n).max(0) as usize
    }
}

fn interval<'a>(s: &mut lua_State, op: Op, bytes: &'a [u8]) -> Result<&'a [u8], c_int> {
    let (first, default) = if op == Op::Sub {
        (op.integer(s, 2)?, -1)
    } else {
        let start = op.optional(s, 2, 1)?;
        (start, start)
    };
    let last = op.optional(s, 3, default)?;
    Ok(slice_range(bytes, first, last))
}

fn slice_range(bytes: &[u8], first: i64, last: i64) -> &[u8] {
    let end = if last >= 0 {
        bytes.len().min(last as usize)
    } else {
        (bytes.len() as i64 + last + 1).max(0) as usize
    };
    bytes
        .get(initial(first, bytes.len())..end)
        .unwrap_or_default()
}

// Fixed-result calls with a rooted string and native integer positions.
// No callback, allocation or GC can run while the slice is borrowed.
#[inline(always)]
pub(crate) fn byte_call(s: &mut lua_State, a: usize, f: lua_CFunction, wanted: usize) -> bool {
    if !std::ptr::fn_addr_eq(f, Byte as lua_CFunction) || s.top <= a + 1 {
        return false;
    }
    let Some(string) = s.slot(a + 1).string() else {
        return false;
    };
    let bytes = unsafe { string_view(string).as_bytes() };
    // A single index has no upper bound to normalize and no range
    // overflow. Keep the dispatch guard cheap for other callees too.
    if s.top == a + 3 && s.slot(a + 2).tt != LUA_TNIL {
        let Some(first) = s.slot(a + 2).as_integer() else {
            return false;
        };
        if first <= 0 {
            return byte_range(s, a, bytes, wanted);
        }
        if wanted != 0
            && let Some(&byte) = bytes.get((first - 1) as usize)
        {
            s.put(a, TValue::integer(byte.into()));
            s.top = a + 1;
        } else {
            s.top = a;
        }
        return true;
    }
    byte_range(s, a, bytes, wanted)
}

#[inline(never)]
fn byte_range(s: &mut lua_State, a: usize, bytes: &[u8], wanted: usize) -> bool {
    let optional = |at: usize, default: i64| {
        if at >= s.top || s.slot(at).tt == LUA_TNIL {
            Some(default)
        } else {
            s.slot(at).as_integer()
        }
    };
    let Some(first) = optional(a + 2, 1) else {
        return false;
    };
    let Some(last) = optional(a + 3, first) else {
        return false;
    };
    let part = slice_range(bytes, first, last);
    // Larger ranges must retain the normal reserve and overflow checks.
    if part.len() > LUA_MINSTACK {
        return false;
    }
    let n = wanted.min(part.len());
    for (i, &byte) in part[..n].iter().enumerate() {
        s.put(a + i, TValue::integer(byte.into()));
    }
    s.top = a + n;
    true
}

// A missed substring or character may be interned by the slow call itself.
// Search eligibility depends on each pattern, not just the callee address.
#[inline]
pub(crate) fn retry_call(f: lua_CFunction) -> bool {
    std::ptr::fn_addr_eq(f, Sub as lua_CFunction)
        || std::ptr::fn_addr_eq(f, Char as lua_CFunction)
        || cache_candidate(f)
}

#[inline]
pub(crate) fn cache_candidate(f: lua_CFunction) -> bool {
    std::ptr::fn_addr_eq(f, Find as lua_CFunction)
        || std::ptr::fn_addr_eq(f, Match as lua_CFunction)
        || transform_kind(f).is_some()
}

// No callbacks or allocation while borrowing the rooted input string.
#[inline(always)]
pub(crate) fn short_call(s: &mut lua_State, a: usize, f: lua_CFunction) -> Option<TValue> {
    let n = s.top - a - 1;
    // Only actual strings need no conversion, allocation or callback.
    // The dispatch guard already excludes enabled debug hooks.
    if n != 0 && std::ptr::fn_addr_eq(f, Len as lua_CFunction) {
        let value = s.slot(a + 1);
        value.string()?;
        return Some(TValue::integer(Text(value).bytes().len() as i64));
    }
    if std::ptr::fn_addr_eq(f, Char as lua_CFunction) {
        return short_char(s, a, n);
    }
    if n < 2 || !std::ptr::fn_addr_eq(f, Sub as lua_CFunction) {
        return None;
    }
    short_sub(s, a, n)
}

#[inline(never)]
fn short_char(s: &mut lua_State, a: usize, n: usize) -> Option<TValue> {
    let mut buf = [0u8; 16];
    let out = buf.get_mut(..n)?;
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::try_from(s.slot(a + 1 + i).as_integer()?).ok()?;
    }
    s.cached_string(out)
}

#[inline(never)]
fn short_sub(s: &mut lua_State, a: usize, n: usize) -> Option<TValue> {
    let p = s.slot(a + 1).string()?;
    let first = s.slot(a + 2).as_integer()?;
    let last = if n < 3 || s.slot(a + 3).tt == LUA_TNIL {
        -1
    } else {
        s.slot(a + 3).as_integer()?
    };
    let bytes = unsafe { string_view(p).as_bytes() };
    s.cached_string(slice_range(bytes, first, last))
}

fn byte(s: &mut lua_State, bytes: &[u8]) -> Results {
    let part = interval(s, Op::Byte, bytes)?;
    let n = c_int::try_from(part.len()).map_err(|_| error(s, b"string slice too long"))?;
    if !s.reserve(part.len()) {
        return Err(error(s, b"stack overflow (string slice too long)"));
    }
    for &b in part {
        s.push(TValue::integer(b.into()));
    }
    Ok(n)
}

fn chr(s: &mut lua_State) -> Results {
    let n = s.top - s.base;
    let l = s as *mut lua_State;
    let fill = |buf: &mut super::lbuffer::Buffer| {
        let mut failed = None;
        buf.write_result(n, |s, out| {
            if n == 0 {
                return Some(());
            }
            let slots = s.live_slots(s.base, s.base + n);
            for (i, (slot, dst)) in slots.iter().zip(out).enumerate() {
                let v = slot.get();
                let integer = v.as_integer().or_else(|| v.numeric()?.to_integer());
                let Some(byte) = integer.and_then(|x| u8::try_from(x).ok()) else {
                    failed = Some(i as c_int + 1);
                    break;
                };
                *dst = byte;
            }
            Some(())
        })?;
        if let Some(idx) = failed {
            // Resolve the ordinary argument diagnostic only after releasing
            // all borrowed slots and the destination. It can run Lua.
            let s = unsafe { &mut *l };
            Op::Char.integer(s, idx)?;
            return Err(Op::Char.arg_error(s, idx, "value out of range"));
        }
        Ok(())
    };
    // SAFETY: the active frame owns all arguments and the buffer.
    unsafe { with_buffer(l, fill) }?;
    Ok(1)
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn convert_case(op: Op, bytes: &[u8], out: &mut [u8]) {
    unsafe extern "C" {
        fn __ctype_tolower_loc() -> *const *const i32;
        fn __ctype_toupper_loc() -> *const *const i32;
    }
    // SAFETY: glibc's ctype.h exposes mappings valid for all unsigned
    // char values. Fetch the current thread's locale once per conversion.
    // No callback, allocation or setlocale is possible inside this loop.
    let table = unsafe {
        let loc = if op == Op::Upper {
            __ctype_toupper_loc()
        } else {
            __ctype_tolower_loc()
        };
        &*(*loc).cast::<[i32; 256]>()
    };
    for (dst, &byte) in out.iter_mut().zip(bytes) {
        *dst = table[usize::from(byte)] as u8;
    }
}

#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
fn convert_case(op: Op, bytes: &[u8], out: &mut [u8]) {
    unsafe extern "C" {
        fn tolower(c: c_int) -> c_int;
        fn toupper(c: c_int) -> c_int;
    }
    let convert = if op == Op::Upper { toupper } else { tolower };
    for (dst, &byte) in out.iter_mut().zip(bytes) {
        *dst = unsafe { convert(byte.into()) } as u8;
    }
}

fn transform(s: &mut lua_State, op: Op, len: usize) -> Results {
    let fill = |s: &lua_State, out: &mut [u8]| {
        let bytes = s.stack_string(1)?.as_bytes();
        if bytes.len() != out.len() {
            return None;
        }
        transform_bytes(op, bytes, out);
        Some(())
    };
    // SAFETY: only the length crosses a possible box allocation.
    unsafe { with_buffer(s, |buf| buf.write_result(len, fill)) }?;
    Ok(1)
}

fn rep(s: &mut lua_State, len: usize) -> Results {
    let n = Op::Rep.integer(s, 2)?;
    let separator = if s.stack_value(3).is_none_or(|v| v.tt == LUA_TNIL) {
        0
    } else {
        Op::Rep.text(s, 3)?.bytes().len()
    };
    if n <= 0 || (len == 0 && separator == 0) {
        return push_bytes(s, b"");
    }
    let Some(unit) = len
        .checked_add(separator)
        .filter(|&unit| unit <= isize::MAX as usize / n as usize)
    else {
        return Err(error(s, b"resulting string too large"));
    };
    let size = unit * n as usize - separator;
    let fill = |s: &lua_State, out: &mut [u8]| {
        let bytes = s.stack_string(1)?.as_bytes();
        let sep = if separator == 0 {
            &[][..]
        } else {
            s.stack_string(3)?.as_bytes()
        };
        if bytes.len() != len || sep.len() != separator {
            return None;
        }
        // Fill the first unit, then double the valid prefix on each copy.
        out[..len].copy_from_slice(bytes);
        if n > 1 {
            out[len..unit].copy_from_slice(sep);
            if unit == 1 {
                let byte = out[0];
                out.fill(byte);
            } else {
                let mut used = unit;
                while used < size {
                    let copy = used.min(size - used);
                    out.copy_within(..copy, used);
                    used += copy;
                }
            }
        }
        Some(())
    };
    // SAFETY: the arguments are read only after the box has grown and the
    // buffer remains on top for luaL_pushresult.
    unsafe { with_buffer(s, |buf| buf.write_result(size, fill)) }?;
    Ok(1)
}

fn dump(s: &mut lua_State) -> Results {
    let function = s
        .stack_value(1)
        .filter(|v| v.lua_closure().is_some())
        .ok_or_else(|| Op::Dump.arg_error(s, 1, "Lua function expected"))?;
    let strip = s.stack_value(2).is_some_and(TValue::truth);
    let bytes = crate::core::ldump::encode_live(s, function, strip).ok_or_else(|| memory(s))?;
    if bytes.len() <= super::lbuffer::LUAL_BUFFERSIZE {
        return push_bytes(s, &bytes);
    }
    // The encoder has finished borrowing the prototype. Growing a Lua
    // buffer may call the registry metatable and relocate the stack.
    // SAFETY: only independently owned bytes survive that call. On an
    // error the active Lua frame closes its box before propagating it.
    unsafe { with_buffer(s, |b| b.append(&bytes)) }?;
    Ok(1)
}

#[inline]
fn transform_kind(f: lua_CFunction) -> Option<Op> {
    if std::ptr::fn_addr_eq(f, Lower as lua_CFunction) {
        Some(Op::Lower)
    } else if std::ptr::fn_addr_eq(f, Upper as lua_CFunction) {
        Some(Op::Upper)
    } else if std::ptr::fn_addr_eq(f, Reverse as lua_CFunction) {
        Some(Op::Reverse)
    } else {
        None
    }
}

fn transform_bytes(op: Op, bytes: &[u8], out: &mut [u8]) {
    if op == Op::Reverse {
        for (b, v) in out.iter_mut().zip(bytes.iter().rev()) {
            *b = *v;
        }
    } else {
        convert_case(op, bytes, out);
    }
}

// Called only when the normal frame would not grow or run a hook. Resolve
// the locale on each call. A missing result or a due GC step must dispatch.
#[inline(never)]
pub(crate) fn cached_result(
    s: &mut lua_State,
    a: usize,
    f: lua_CFunction,
) -> Option<(TValue, TValue)> {
    let Some(op) = transform_kind(f) else {
        return pattern::position_call(s, a, f);
    };
    if s.top <= a + 1 || s.slot(a + 1).tt != (LUA_VSHRSTR | 64) {
        return None;
    }
    let src = Text(s.slot(a + 1));
    let input = src.bytes();
    let mut local = [0_u8; SMALL];
    let out = local.get_mut(..input.len())?;
    transform_bytes(op, input, out);
    Some((s.cached_string(out)?, TValue::NIL))
}

mod pattern {
    use super::*;
    use crate::core::{ldo::luaD_call, ltm::luaV_get};

    // Match positions are offsets into the immutable subject. Nothing in
    // this state points into the Lua value stack or a previous invocation.
    const LIMIT: usize = 32;
    const DEPTH: u8 = 200;
    #[derive(Clone, Copy)]
    enum Capture {
        Open(usize),
        Text(usize, usize),
        Position(usize),
    }

    struct Matcher<'a> {
        src: &'a [u8],
        pat: &'a [u8],
        slots: [Capture; LIMIT],
        used: usize,
    }

    enum Invalid {
        Message(&'static [u8]),
        Capture(usize),
    }

    impl Invalid {
        #[cold]
        fn raise(self, s: &mut lua_State) -> c_int {
            match self {
                Self::Message(msg) => error(s, msg),
                Self::Capture(n) => error(s, format!("invalid capture index %{n}").as_bytes()),
            }
        }
    }

    // Use the process LC_CTYPE in the same way as lower and upper. Feed
    // unsigned bytes to libc, including those above 127 and embedded NULs.
    unsafe extern "C" {
        fn isalpha(c: c_int) -> c_int;
        fn iscntrl(c: c_int) -> c_int;
        fn isdigit(c: c_int) -> c_int;
        fn isgraph(c: c_int) -> c_int;
        fn islower(c: c_int) -> c_int;
        fn ispunct(c: c_int) -> c_int;
        fn isspace(c: c_int) -> c_int;
        fn isupper(c: c_int) -> c_int;
        fn isalnum(c: c_int) -> c_int;
        fn isxdigit(c: c_int) -> c_int;
    }

    #[inline(always)]
    fn class(byte: u8, spec: u8) -> bool {
        let c = c_int::from(byte);
        let present = unsafe {
            match spec.to_ascii_lowercase() {
                b'a' => isalpha(c) != 0,
                b'c' => iscntrl(c) != 0,
                b'd' => isdigit(c) != 0,
                b'g' => isgraph(c) != 0,
                b'l' => islower(c) != 0,
                b'p' => ispunct(c) != 0,
                b's' => isspace(c) != 0,
                b'u' => isupper(c) != 0,
                b'w' => isalnum(c) != 0,
                b'x' => isxdigit(c) != 0,
                b'z' => byte == 0,
                _ => return byte == spec,
            }
        };
        present == spec.is_ascii_lowercase()
    }

    // The first ']' is literal, including after a leading '^'. Check
    // syntax lazily so an unreachable malformed suffix stays unreachable.
    fn atom_end(p: &[u8], at: usize) -> Result<usize, Invalid> {
        match p[at] {
            b'%' if at + 1 == p.len() => {
                Err(Invalid::Message(b"malformed pattern (ends with '%')"))
            }
            b'%' => Ok(at + 2),
            b'[' => {
                let mut i = at + 1 + usize::from(p.get(at + 1) == Some(&b'^'));
                while let Some(&c) = p.get(i) {
                    i += if c == b'%' { 2 } else { 1 };
                    if p.get(i) == Some(&b']') {
                        return Ok(i + 1);
                    }
                }
                Err(Invalid::Message(b"malformed pattern (missing ']')"))
            }
            _ => Ok(at + 1),
        }
    }

    // Decode a validated bracket atom once for a long unanchored search.
    // Keep locale classes and unusual escape boundaries on the general path.
    #[inline(never)]
    fn find_set(src: &[u8], atom: &[u8]) -> Option<usize> {
        let negated = atom[1] == b'^';
        let mut rest = &atom[1 + usize::from(negated)..atom.len() - 1];
        let mut members = [false; 256];
        while let Some(&first) = rest.first() {
            match rest {
                [b'%', b'z', tail @ ..] => {
                    members[0] = true;
                    rest = tail;
                }
                [b'%', ..] => return src.iter().position(|&c| bracket(c, atom)),
                [lo, b'-', hi, tail @ ..] => {
                    if lo <= hi {
                        members[*lo as usize..=*hi as usize].fill(true);
                    }
                    rest = tail;
                }
                _ => {
                    members[first as usize] = true;
                    rest = &rest[1..];
                }
            }
        }
        src.iter().position(|&c| members[c as usize] != negated)
    }

    fn bracket(byte: u8, atom: &[u8]) -> bool {
        let negated = atom[1] == b'^';
        let mut rest = &atom[1 + usize::from(negated)..atom.len() - 1];
        while let Some(&first) = rest.first() {
            let (matches, width) = match rest {
                [b'%', spec, ..] => (class(byte, *spec), 2),
                // A range can consume the first '%' in a '%%' pair as
                // its upper endpoint. The remaining '%' then escapes the
                // closing bracket, just as in Lua's matchbracketclass.
                [b'%'] => (byte == b']', 1),
                [a, b'-', b, ..] => (*a <= byte && byte <= *b, 3),
                _ => (first == byte, 1),
            };
            if matches {
                return !negated;
            }
            rest = &rest[width..];
        }
        negated
    }

    #[inline(always)]
    fn single(src: &[u8], at: usize, atom: &[u8]) -> bool {
        let Some(&c) = src.get(at) else { return false };
        match atom[0] {
            b'.' => true,
            b'%' => class(c, atom[1]),
            b'[' => bracket(c, atom),
            literal => literal == c,
        }
    }

    fn balance(src: &[u8], start: usize, left: u8, right: u8) -> Option<usize> {
        if src.get(start) != Some(&left) {
            return None;
        }
        let mut count = 1usize;
        for (i, &c) in src[start + 1..].iter().enumerate() {
            if c == right {
                count -= 1;
                if count == 0 {
                    return Some(start + 2 + i);
                }
            } else if c == left {
                count += 1;
            }
        }
        None
    }

    impl<'a> Matcher<'a> {
        fn new(src: &'a [u8], pat: &'a [u8]) -> Self {
            Self {
                src,
                pat,
                slots: [Capture::Open(0); LIMIT],
                used: 0,
            }
        }

        fn at(&mut self, s: &mut lua_State, start: usize) -> Result<Option<usize>, c_int> {
            self.used = 0;
            self.visit(start, 0, DEPTH).map_err(|e| e.raise(s))
        }

        // Iterate literal runs and tail calls. Recurse only for choices or
        // capture boundaries, undoing each failed capture before retrying.
        fn visit(
            &mut self,
            mut i: usize,
            mut j: usize,
            depth: u8,
        ) -> Result<Option<usize>, Invalid> {
            let left = depth
                .checked_sub(1)
                .ok_or(Invalid::Message(b"pattern too complex"))?;
            let (src, pat) = (self.src, self.pat);
            while let Some(&op) = pat.get(j) {
                match op {
                    b'(' => {
                        if self.used == LIMIT {
                            return Err(Invalid::Message(b"too many captures"));
                        }
                        let pos = pat.get(j + 1) == Some(&b')');
                        self.slots[self.used] = if pos {
                            Capture::Position(i)
                        } else {
                            Capture::Open(i)
                        };
                        self.used += 1;
                        let found = self.visit(i, j + 1 + usize::from(pos), left)?;
                        if found.is_none() {
                            self.used -= 1;
                        }
                        return Ok(found);
                    }
                    b')' => {
                        let slot = self.slots[..self.used]
                            .iter()
                            .rposition(|c| matches!(c, Capture::Open(_)))
                            .ok_or(Invalid::Message(b"invalid pattern capture"))?;
                        let Capture::Open(start) = self.slots[slot] else {
                            unreachable!()
                        };
                        self.slots[slot] = Capture::Text(start, i);
                        let found = self.visit(i, j + 1, left)?;
                        if found.is_none() {
                            self.slots[slot] = Capture::Open(start);
                        }
                        return Ok(found);
                    }
                    b'$' if j + 1 == pat.len() => return Ok((i == src.len()).then_some(i)),
                    b'%' => match pat.get(j + 1) {
                        Some(b'b') => {
                            let Some(&[open, close]) = pat.get(j + 2..j + 4) else {
                                return Err(Invalid::Message(
                                    b"malformed pattern (missing arguments to '%b')",
                                ));
                            };
                            let Some(end) = balance(src, i, open, close) else {
                                return Ok(None);
                            };
                            i = end;
                            j += 4;
                            continue;
                        }
                        Some(b'f') => {
                            if pat.get(j + 2) != Some(&b'[') {
                                return Err(Invalid::Message(b"missing '[' after '%f' in pattern"));
                            }
                            let end = atom_end(pat, j + 2)?;
                            let set = &pat[j + 2..end];
                            let previous = if i == 0 { 0 } else { src[i - 1] };
                            let current = src.get(i).copied().unwrap_or(0);
                            if bracket(previous, set) || !bracket(current, set) {
                                return Ok(None);
                            }
                            j = end;
                            continue;
                        }
                        Some(digit @ b'0'..=b'9') => {
                            let n = usize::from(*digit - b'0');
                            if n == 0 || n > self.used {
                                return Err(Invalid::Capture(n));
                            }
                            match self.slots[n - 1] {
                                Capture::Open(_) => return Err(Invalid::Capture(n)),
                                Capture::Position(_) => return Ok(None),
                                Capture::Text(start, end) => {
                                    if !src[i..].starts_with(&src[start..end]) {
                                        return Ok(None);
                                    }
                                    i += end - start;
                                }
                            }
                            j += 2;
                            continue;
                        }
                        _ => {}
                    },
                    _ => {}
                }
                let end = atom_end(pat, j)?;
                let atom = &pat[j..end];
                let suffix = pat.get(end);
                if !single(src, i, atom) {
                    if matches!(suffix, Some(b'*' | b'?' | b'-')) {
                        j = end + 1;
                        continue;
                    }
                    return Ok(None);
                }
                match suffix {
                    Some(b'?') => {
                        if let Some(found) = self.visit(i + 1, end + 1, left)? {
                            return Ok(Some(found));
                        }
                        j = end + 1;
                    }
                    Some(b'+' | b'*') => {
                        let first = i + usize::from(suffix == Some(&b'+'));
                        let mut last = i + 1;
                        // Decode a repeated class once and keep libc locale semantics.
                        if let [b'%', spec] = atom {
                            let run = |kind| {
                                let bytes = &src[last..];
                                bytes
                                    .iter()
                                    .position(|&b| !class(b, kind))
                                    .unwrap_or(bytes.len())
                            };
                            last += match *spec {
                                b'a' => run(b'a'),
                                b'd' => run(b'd'),
                                b'w' => run(b'w'),
                                b's' => run(b's'),
                                other => run(other),
                            };
                        } else {
                            while single(src, last, atom) {
                                last += 1;
                            }
                        }
                        for candidate in (first..=last).rev() {
                            if let Some(found) = self.visit(candidate, end + 1, left)? {
                                return Ok(Some(found));
                            }
                        }
                        return Ok(None);
                    }
                    Some(b'-') => loop {
                        if let Some(found) = self.visit(i, end + 1, left)? {
                            return Ok(Some(found));
                        }
                        if !single(src, i, atom) {
                            return Ok(None);
                        }
                        i += 1;
                    },
                    _ => {
                        i += 1;
                        j = end;
                    }
                }
            }
            Ok(Some(i))
        }

        // %0 always denotes the full match. %1 also has that meaning when
        // the pattern contains no captures.
        fn capture(&self, n: usize, start: usize, end: usize) -> Result<Capture, Invalid> {
            if n == 0 || (n == 1 && self.used == 0) {
                return Ok(Capture::Text(start, end));
            }
            if n > self.used {
                return Err(Invalid::Capture(n));
            }
            match self.slots[n - 1] {
                Capture::Open(_) => Err(Invalid::Message(b"unfinished capture")),
                other => Ok(other),
            }
        }

        fn push(&self, s: &mut lua_State, start: usize, end: usize, count: usize) -> Results {
            if !s.reserve(count + 2) {
                return Err(error(s, b"stack overflow (too many captures)"));
            }
            for n in 1..=count {
                match self.capture(n, start, end).map_err(|e| e.raise(s))? {
                    Capture::Text(a, b) => {
                        push_bytes(s, &self.src[a..b])?;
                    }
                    Capture::Position(pos) => s.push(TValue::integer(pos as i64 + 1)),
                    Capture::Open(_) => unreachable!(),
                }
            }
            Ok(count as c_int)
        }
    }

    // Search within a borrowed byte slice, including embedded zeroes.
    fn locate(bytes: &[u8], byte: u8) -> Option<usize> {
        if bytes.len() < 16 {
            return bytes.iter().position(|&b| b == byte);
        }
        use std::ffi::c_void;
        unsafe extern "C" {
            fn memchr(ptr: *const c_void, ch: c_int, len: usize) -> *mut c_void;
        }
        // SAFETY: memchr only reads the specified slice. A non-null result
        // points inside it. No pointer escapes or is used to mutate the slice.
        let hit = unsafe { memchr(bytes.as_ptr().cast(), byte.into(), bytes.len()) };
        (!hit.is_null()).then(|| hit.addr() - bytes.as_ptr().addr())
    }

    fn literal(rest: &[u8], pat: &[u8]) -> Option<usize> {
        let Some(&first) = pat.first() else {
            return Some(0);
        };
        if pat.len() == 1 {
            return locate(rest, first);
        }
        let last = rest.len().checked_sub(pat.len())?;
        let mut i = 0;
        while i <= last {
            i += locate(&rest[i..=last], first)?;
            if rest[i + 1..i + pat.len()] == pat[1..] {
                return Some(i);
            }
            i += 1;
        }
        None
    }

    fn literal_pattern(p: &[u8]) -> bool {
        !p.iter().any(|c| b"^$*+?.([%-".contains(c))
    }

    // Match with the regular depth
    // and syntax checks. Reuse short, already interned strings only when no
    // GC step is due. Captures requiring allocation keep the normal C frame.
    #[inline(never)]
    fn cached_results(
        s: &mut lua_State,
        src: &[u8],
        p: &[u8],
        init: usize,
        finding: bool,
        anchored: bool,
    ) -> Option<(TValue, TValue)> {
        if finding && p.contains(&b'(') {
            return None;
        }
        let mut matcher = Matcher::new(src, p);
        // Unanchored capture patterns may match later, including an empty
        // match at the end. Each attempt starts with a fresh capture count.
        let mut start = init;
        let end = loop {
            matcher.used = 0;
            if let Some(end) = matcher.visit(start, 0, DEPTH).ok()? {
                break end;
            }
            if anchored || start == src.len() {
                return Some((TValue::NIL, TValue::NIL));
            }
            start += 1;
        };
        if finding {
            return Some((
                TValue::integer((start + 1) as i64),
                TValue::integer(end as i64),
            ));
        }
        if matcher.used > 2 {
            return None;
        }
        let mut result = [TValue::NIL; 2];
        for (i, slot) in result.iter_mut().take(matcher.used.max(1)).enumerate() {
            *slot = match matcher.capture(i + 1, start, end).ok()? {
                Capture::Text(a, b) => s.cached_string(&src[a..b])?,
                Capture::Position(pos) => TValue::integer(pos as i64 + 1),
                Capture::Open(_) => return None,
            };
        }
        Some((result[0], result[1]))
    }

    // Argument conversions, malformed patterns and allocations stay in the C frame.
    #[inline(never)]
    pub(crate) fn position_call(
        s: &mut lua_State,
        a: usize,
        f: lua_CFunction,
    ) -> Option<(TValue, TValue)> {
        let finding = std::ptr::fn_addr_eq(f, Find as lua_CFunction);
        if (!finding && !std::ptr::fn_addr_eq(f, Match as lua_CFunction)) || s.top <= a + 2 {
            return None;
        }
        let src = Text(s.slot(a + 1));
        let pat = Text(s.slot(a + 2));
        src.0.string()?;
        pat.0.string()?;
        let src = src.bytes();
        let pat = pat.bytes();
        let pos = if s.top <= a + 3 || s.slot(a + 3).tt == LUA_TNIL {
            1
        } else {
            s.slot(a + 3).as_integer()?
        };
        let init = initial(pos, src.len());
        let miss = Some((TValue::NIL, TValue::NIL));
        let Some(rest) = src.get(init..) else {
            return miss;
        };
        let found = |start: usize, end: usize| {
            Some((
                TValue::integer((start + 1) as i64),
                TValue::integer(end as i64),
            ))
        };
        if finding && (s.top > a + 4 && s.slot(a + 4).truth() || literal_pattern(pat)) {
            return match literal(rest, pat) {
                Some(i) => found(init + i, init + i + pat.len()),
                None => miss,
            };
        }
        // A single character class with an optional repetition has no
        // backtracking when followed only by a position capture or end.
        let anchor = pat.strip_prefix(b"^");
        let p = anchor.unwrap_or(pat);
        let mut complex = || {
            // Limit speculative work on misses and on uncached captures.
            if anchor.is_none()
                && (finding || !p.starts_with(b"(") || rest.len() > 64 || p.len() > 32)
            {
                return None;
            }
            cached_results(s, src, p, init, finding, anchor.is_some())
        };
        match p {
            [b'[', ..] => {}
            [b'%', spec, ..] if !matches!(spec, b'b' | b'f' | b'0'..=b'9') => {}
            _ => return complex(),
        }
        let width = atom_end(p, 0).ok()?;
        let (atom, tail) = p.split_at(width);
        let tail = if finding {
            tail
        } else {
            let Some(body) = tail.strip_suffix(b"()") else {
                return complex();
            };
            body
        };
        // Hoist simple set and range decoding out of the scan. The atom
        // boundary was already checked, so a trailing unescaped '%' is
        // impossible. Leave escape classes and compound ranges to the matcher.
        if finding && tail.is_empty() && anchor.is_none() {
            let hit = match atom {
                [b'[', a, b, b']'] if !matches!(a, b'^' | b'%') => {
                    rest.iter().position(|c| c == a || c == b)
                }
                [b'[', lo, b'-', hi, b']'] if !matches!(lo, b'^' | b'%') => {
                    rest.iter().position(|c| lo <= c && c <= hi)
                }
                [b'[', b'^', lo, b'-', hi, b']'] if *lo != b'%' => {
                    rest.iter().position(|c| c < lo || c > hi)
                }
                [b'[', ..] if rest.len() >= 16 => find_set(rest, atom),
                _ => rest.iter().position(|&c| single(&[c], 0, atom)),
            };
            return match hit {
                Some(i) => found(init + i, init + i + 1),
                None => miss,
            };
        }
        let start = match tail {
            b"*" | b"?" | b"-" => init,
            b"" | b"+" => {
                let mut i = init;
                while !single(src, i, atom) {
                    if anchor.is_some() || i >= src.len() {
                        return miss;
                    }
                    i += 1;
                }
                i
            }
            _ => return complex(),
        };
        let mut end = start + usize::from(tail == b"+");
        match tail {
            b"*" | b"+" => {
                // A four-literal set needs no per-byte bracket decoding.
                // Ranges, escapes and negation retain the regular matcher.
                match atom {
                    // Keep the C locale's definition of whitespace.
                    b"%s" => {
                        while let Some(&ch) = src.get(end) {
                            if !class(ch, b's') {
                                break;
                            }
                            end += 1;
                        }
                    }
                    [b'[', a, b, c, d, b']']
                        if *a != b'^' && !atom.contains(&b'%') && *b != b'-' && *c != b'-' =>
                    {
                        while let Some(ch) = src.get(end) {
                            if ch != a && ch != b && ch != c && ch != d {
                                break;
                            }
                            end += 1;
                        }
                    }
                    _ => {
                        while single(src, end, atom) {
                            end += 1;
                        }
                    }
                }
            }
            b"?" => end += usize::from(single(src, end, atom)),
            b"-" => {}
            _ => end += 1,
        }
        if finding {
            found(start, end)
        } else {
            Some((TValue::integer((end + 1) as i64), TValue::NIL))
        }
    }

    pub(super) fn search(s: &mut lua_State, op: Op, src: &[u8]) -> Results {
        let pattern = op.text(s, 2)?;
        let p = pattern.bytes();
        let init = initial(op.optional(s, 3, 1)?, src.len());
        let finding = op == Op::Find;
        let plain = finding && (s.stack_value(4).is_some_and(TValue::truth) || literal_pattern(p));
        if plain {
            let index = src.get(init..).and_then(|rest| literal(rest, p));
            if let Some(i) = index {
                s.push(TValue::integer((init + i + 1) as i64));
                s.push(TValue::integer((init + i + p.len()) as i64));
                return Ok(2);
            }
        } else {
            let anchor = p.strip_prefix(b"^");
            let mut matcher = Matcher::new(src, anchor.unwrap_or(p));
            // Only skip positions when the first atom must consume a literal.
            // Leave optional prefixes, anchors and invalid captures to visit.
            let prefix = p.first().copied().filter(|b| {
                anchor.is_none()
                    && !b"()$.[%".contains(b)
                    && !matches!(p.get(1), Some(b'*' | b'-' | b'?'))
            });
            let mut start = init;
            while start <= src.len() {
                if let Some(b) = prefix {
                    let Some(skip) = locate(&src[start..], b) else {
                        break;
                    };
                    start += skip;
                }
                if let Some(end) = matcher.at(s, start)? {
                    if finding {
                        s.push(TValue::integer(start as i64 + 1));
                        s.push(TValue::integer(end as i64));
                        return Ok(2 + matcher.push(s, start, end, matcher.used)?);
                    }
                    return matcher.push(s, start, end, matcher.used.max(1));
                }
                if anchor.is_some() {
                    break;
                }
                start += 1;
            }
        }
        s.push(TValue::NIL);
        Ok(1)
    }

    #[cfg(not(feature = "c-api"))]
    use rs_string_next as rs_wrap_string_next;
    #[cfg(feature = "c-api")]
    #[allow(improper_ctypes, reason = "opaque lua_State handle")]
    unsafe extern "C" {
        fn rs_wrap_string_next(l: *mut lua_State) -> c_int;
    }

    pub(super) fn gmatch(s: &mut lua_State, subject: &Text) -> Results {
        let pattern = Op::Gmatch.text(s, 2)?;
        let init = initial(Op::Gmatch.optional(s, 3, 1)?, subject.bytes().len());
        s.push(subject.0);
        s.push(pattern.0);
        s.push(TValue::integer(init as i64));
        let iterator = s
            .luaF_newCclosure(rs_wrap_string_next, 3)
            .ok_or_else(|| memory(s))?;
        s.push(iterator);
        s.luaC_checkGC();
        Ok(1)
    }

    fn next(s: &mut lua_State) -> Results {
        let up = |n| s.value(LUA_REGISTRYINDEX - n).unwrap_or(TValue::NIL);
        let (subject, pattern, cursor) = (up(1), up(2), up(3).as_integer());
        if subject.string().is_none() || pattern.string().is_none() || cursor.is_none() {
            return Err(error(s, b"invalid gmatch state"));
        }
        let (src, p) = (Text(subject), Text(pattern));
        let mut matcher = Matcher::new(src.bytes(), p.bytes());
        // Negative cursors encode the complement of the previous match's
        // end. Suppress a second match ending at exactly that position.
        let cursor = cursor.unwrap();
        let init = if cursor < 0 { !cursor } else { cursor } as usize;
        for start in init..=matcher.src.len() {
            if let Some(end) = matcher.at(s, start)?
                && (cursor >= 0 || end != init)
            {
                let Some(slot) = s.slot(s.base - 1).c_upvalue(3) else {
                    return Err(error(s, b"invalid gmatch state"));
                };
                unsafe { slot.write(TValue::integer(!(end as i64))) };
                return matcher.push(s, start, end, matcher.used.max(1));
            }
        }
        Ok(0)
    }

    #[cfg(all(feature = "rust-api", feature = "c-api"))]
    pub(super) const NEXT: crate::libs::builtin::Entry =
        (rs_wrap_string_next, |l| next(unsafe { &mut *l }));

    #[cfg_attr(feature = "c-api", unsafe(no_mangle))]
    unsafe extern "C" fn rs_string_next(l: *mut lua_State) -> c_int {
    let l = crate::core::active::resolve(l);
        next(unsafe { &mut *l }).unwrap_or_else(|rc| -rc)
    }

    fn expand(
        s: &mut lua_State,
        out: &mut Buffer,
        replacement: &[u8],
        matcher: &Matcher,
        start: usize,
        end: usize,
    ) -> Result<(), c_int> {
        let mut rest = replacement;
        while let Some(at) = rest.iter().position(|&c| c == b'%') {
            out.append(s, &rest[..at])?;
            match rest.get(at + 1) {
                Some(b'%') => out.append(s, b"%")?,
                Some(d @ b'0'..=b'9') => {
                    let n = usize::from(*d - b'0');
                    match matcher.capture(n, start, end).map_err(|e| e.raise(s))? {
                        Capture::Text(a, b) => out.append(s, &matcher.src[a..b])?,
                        Capture::Position(pos) => {
                            let mut digits = [0; 64];
                            let len = TValue::integer(pos as i64 + 1)
                                .luaO_tostringbuff(&mut digits)
                                .unwrap();
                            out.append(s, &digits[..len])?;
                        }
                        Capture::Open(_) => unreachable!(),
                    }
                }
                _ => return Err(error(s, b"invalid use of '%' in replacement string")),
            }
            rest = &rest[at + 2..];
        }
        out.append(s, rest)
    }

    // Callbacks can relocate the stack, run GC or enter gsub recursively.
    // Root the key and result on the stack, reacquiring the state after
    // any operation capable of executing Lua or host code.
    unsafe fn dynamic(
        l: *mut lua_State,
        matcher: &Matcher,
        start: usize,
        end: usize,
    ) -> Result<(), c_int> {
        let s = unsafe { &mut *l };
        let replacement = s.slot(s.base + 2);
        if replacement.table().is_some() {
            matcher.push(s, start, end, 1)?;
            let key = s.slot(s.top - 1);
            let value = unsafe { luaV_get(l, replacement, key) }?;
            let s = unsafe { &mut *l };
            s.put(s.top - 1, value);
        } else {
            s.push(replacement);
            let count = matcher.push(s, start, end, matcher.used.max(1))?;
            let status = unsafe { luaD_call(l, count, 1) };
            if status != LUA_OK {
                return Err(status);
            }
        }
        Ok(())
    }

    pub(super) unsafe fn gsub(l: *mut lua_State, subject: &Text) -> Results {
        let s = unsafe { &mut *l };
        let src = subject.bytes();
        let pattern = Op::Gsub.text(s, 2)?;
        let p = pattern.bytes();
        let limit = Op::Gsub.optional(s, 4, src.len() as i64 + 1)?;
        let kind = s.stack_value(3).map(|v| v.tt & 15);
        let dynamic_value = match kind {
            Some(LUA_TFUNCTION | LUA_TTABLE) => true,
            Some(LUA_TSTRING | LUA_TNUMBER) => false,
            _ => return Err(Op::Gsub.type_error(s, 3, "string/function/table")),
        };
        let anchor = p.strip_prefix(b"^");
        let mut matcher = Matcher::new(src, anchor.unwrap_or(p));
        let mut out = Buffer::new(s, 0)?;
        let (mut pos, mut copied, mut count) = (0, 0, 0);
        let mut last = None;
        let mut changed = false;
        while count < limit {
            let found = matcher.at(unsafe { &mut *l }, pos)?;
            if let Some(end) = found
                && Some(end) != last
            {
                count += 1;
                if dynamic_value {
                    unsafe { dynamic(l, &matcher, pos, end) }?;
                    let s = unsafe { &mut *l };
                    let value = s.slot(s.top - 1);
                    if value.truth() {
                        out.append(s, &src[copied..pos])?;
                        if value.string().is_some() {
                            out.append(s, Text(value).bytes())?;
                        } else {
                            let mut buf = [0; 64];
                            let Some(n) = value.luaO_tostringbuff(&mut buf) else {
                                let name = type_name((value.tt & 15).into()).to_string_lossy();
                                return Err(error(
                                    s,
                                    format!("invalid replacement value (a {name})").as_bytes(),
                                ));
                            };
                            out.append(s, &buf[..n])?;
                        }
                        changed = true;
                        copied = end;
                    }
                    s.top -= 1;
                } else {
                    let s = unsafe { &mut *l };
                    let replacement = Op::Gsub.text(s, 3)?;
                    out.append(s, &src[copied..pos])?;
                    expand(s, &mut out, replacement.bytes(), &matcher, pos, end)?;
                    changed = true;
                    copied = end;
                }
                pos = end;
                last = Some(end);
            } else if pos < src.len() {
                pos += 1;
            } else {
                break;
            }
            if anchor.is_some() {
                break;
            }
        }
        let s = unsafe { &mut *l };
        if changed {
            out.append(s, &src[copied..])?;
            push_bytes(s, out.contents())?;
        } else {
            s.push(subject.0);
        }
        s.push(TValue::integer(count));
        Ok(2)
    }
}

mod formatting {
    use super::*;
    use std::ffi::{c_char, c_void};

    unsafe extern "C" {
        fn snprintf(dst: *mut c_char, n: usize, fmt: *const c_char, ...) -> c_int;
        fn iscntrl(c: c_int) -> c_int;
    }

    struct Field<'a> {
        modifiers: &'a [u8],
        code: u8,
    }

    struct Layout {
        width: usize,
        precision: Option<usize>,
        left: bool,
    }

    impl Layout {
        fn text(&self, s: &mut lua_State, out: &mut Buffer, bytes: &[u8]) -> Result<(), c_int> {
            let len = self.precision.unwrap_or(bytes.len()).min(bytes.len());
            let pad = self.width.saturating_sub(len);
            if !self.left {
                out.extend(s, pad)?.fill(b' ');
            }
            out.append(s, &bytes[..len])?;
            if self.left {
                out.extend(s, pad)?.fill(b' ');
            }
            Ok(())
        }
    }

    fn digits(rest: &mut &[u8]) -> usize {
        let mut n = 0;
        for _ in 0..2 {
            let Some(&c @ b'0'..=b'9') = rest.first() else {
                break;
            };
            n = n * 10 + usize::from(c - b'0');
            *rest = &rest[1..];
        }
        n
    }

    impl<'a> Field<'a> {
        fn parse(s: &mut lua_State, rest: &mut &'a [u8]) -> Result<Self, c_int> {
            let n = rest
                .iter()
                .take_while(|c| b"-+#0 123456789.".contains(c))
                .count();
            if n > 20 {
                return Err(error(s, b"invalid format (too long)"));
            }
            let code = rest.get(n).copied().unwrap_or(0);
            let modifiers = &rest[..n];
            *rest = rest.get(n + 1..).unwrap_or_default();
            Ok(Self { modifiers, code })
        }

        #[cold]
        fn invalid(&self, s: &mut lua_State, known: bool) -> c_int {
            let (intro, tail): (&[u8], &[u8]) = if known {
                (b"invalid conversion specification: '%", b"'")
            } else {
                (b"invalid conversion '%", b"' to 'format'")
            };
            let mut msg = intro.to_vec();
            msg.extend_from_slice(self.modifiers);
            if self.code != 0 {
                msg.push(self.code);
            }
            msg.extend_from_slice(tail);
            error(s, &msg)
        }

        fn validate(
            &self,
            s: &mut lua_State,
            flags: &[u8],
            precision: bool,
        ) -> Result<Layout, c_int> {
            let mut rest = self.modifiers;
            while rest.first().is_some_and(|c| flags.contains(c)) {
                rest = &rest[1..];
            }
            if rest.first() == Some(&b'0') {
                return Err(self.invalid(s, true));
            }
            let width = digits(&mut rest);
            let precision = if precision && rest.first() == Some(&b'.') {
                rest = &rest[1..];
                Some(digits(&mut rest))
            } else {
                None
            };
            if !rest.is_empty() {
                return Err(self.invalid(s, true));
            }
            Ok(Layout {
                width,
                precision,
                left: self.modifiers.contains(&b'-'),
            })
        }
    }

    fn pointer(v: TValue) -> *const c_void {
        if v.tt == LUA_VLCF {
            unsafe { v.value.f as *const () as *const c_void }
        } else if v.gc_object().is_some() || matches!(v.tt, LUA_TTHREAD | LUA_TLIGHTUSERDATA) {
            unsafe { v.value.p.cast_const() }
        } else {
            std::ptr::null()
        }
    }

    enum Number {
        Signed(i64),
        Unsigned(u64),
        Float(f64),
        Char(c_int),
        Pointer(*const c_void),
    }

    // Build exactly one conversion from a checked flag/width/precision
    // prefix and an allowlisted conversion. Never pass the Lua format to
    // libc. The longest item is a negative, 309-digit float with 99 decimals.
    fn numeric(
        s: &mut lua_State,
        out: &mut Buffer,
        field: &Field,
        value: Number,
    ) -> Result<(), c_int> {
        let mut form = [0u8; 32];
        form[0] = b'%';
        let mut end = field.modifiers.len() + 1;
        form[1..end].copy_from_slice(field.modifiers);
        if matches!(value, Number::Signed(_) | Number::Unsigned(_)) {
            form[end..end + 2].copy_from_slice(b"ll");
            end += 2;
        }
        form[end] = field.code;
        let mut data = [0u8; 432];
        let ptr = data.as_mut_ptr().cast();
        let fmt = form.as_ptr().cast();
        let n = unsafe {
            match value {
                Number::Signed(i) => snprintf(ptr, data.len(), fmt, i),
                Number::Unsigned(i) => snprintf(ptr, data.len(), fmt, i),
                Number::Float(v) => snprintf(ptr, data.len(), fmt, v),
                Number::Char(c) => snprintf(ptr, data.len(), fmt, c),
                Number::Pointer(p) => snprintf(ptr, data.len(), fmt, p),
            }
        } as usize;
        if n >= data.len() {
            return Err(error(s, b"invalid conversion result"));
        }
        out.append(s, &data[..n])
    }

    fn metafield(s: &mut lua_State, v: TValue, key: &'static [u8]) -> Result<TValue, c_int> {
        let Some(mt) = s.metatable(v).table() else {
            return Ok(TValue::NIL);
        };
        // The format argument remains rooted on the Lua stack during retry.
        let k = s.api_string(key).ok_or_else(|| memory(s))?;
        Ok(unsafe { (*mt).luaH_getshort(k) })
    }

    // Apply __tostring before width and precision. A returned Lua string
    // needs a fresh root because the metamethod call has already ended.
    unsafe fn text(
        l: *mut lua_State,
        arg: c_int,
        field: &Field,
        out: &mut Buffer,
    ) -> Result<(), c_int> {
        let s = unsafe { &mut *l };
        let mut v = s.stack_value(arg).unwrap_or(TValue::NIL);
        let mt = metafield(s, v, b"__tostring")?;
        if mt.tt != LUA_TNIL {
            v = unsafe { luaT_callTM(l, mt, &[v], true) }?;
            let s = unsafe { &mut *l };
            if !matches!(v.tt & 15, LUA_TNUMBER | LUA_TSTRING) {
                return Err(error(s, b"'__tostring' must return a string"));
            }
            s.push(v);
        }
        let s = unsafe { &mut *l };
        let mut number = [0; 64];
        let string = Text(v);
        let mut generic = Buffer::new(s, 0)?;
        let bytes: &[u8] = if v.string().is_some() {
            string.bytes()
        } else if let Some(len) = v.luaO_tostringbuff(&mut number) {
            &number[..len]
        } else if v.tt == LUA_TNIL {
            b"nil"
        } else if v.tt & 15 == LUA_TBOOLEAN {
            if v.truth() { b"true" } else { b"false" }
        } else {
            let name = metafield(s, v, b"__name")?;
            if name.string().is_some() {
                let n = Text(name);
                generic.append(s, n.bytes().split(|&c| c == 0).next().unwrap_or_default())?;
            } else {
                generic.append(s, type_name((v.tt & 15).into()).to_bytes())?;
            }
            generic.append(s, b": ")?;
            numeric(
                s,
                &mut generic,
                &Field {
                    modifiers: b"",
                    code: b'p',
                },
                Number::Pointer(pointer(v)),
            )?;
            generic.contents()
        };
        if field.modifiers.is_empty() {
            out.append(s, bytes)?;
        } else {
            if bytes.contains(&0) {
                return Err(Op::Format.arg_error(s, arg, "string contains zeros"));
            }
            field.validate(s, b"-", true)?.text(s, out, bytes)?;
        }
        if mt.tt != LUA_TNIL {
            s.top -= 1;
        }
        Ok(())
    }

    fn quoted(s: &mut lua_State, out: &mut Buffer, bytes: &[u8]) -> Result<(), c_int> {
        out.append(s, b"\"")?;
        let mut copied = 0;
        for (i, &c) in bytes.iter().enumerate() {
            let escaped = matches!(c, b'"' | b'\\' | b'\n');
            if !escaped && unsafe { iscntrl(c.into()) } == 0 {
                continue;
            }
            out.append(s, &bytes[copied..i])?;
            out.append(s, b"\\")?;
            if escaped {
                out.append(s, &[c])?;
            } else {
                let digits = [b'0' + c / 100, b'0' + c / 10 % 10, b'0' + c % 10];
                let skip = if bytes.get(i + 1).is_some_and(u8::is_ascii_digit) || c >= 100 {
                    0
                } else if c >= 10 {
                    1
                } else {
                    2
                };
                out.append(s, &digits[skip..])?;
            }
            copied = i + 1;
        }
        out.append(s, &bytes[copied..])?;
        out.append(s, b"\"")
    }

    unsafe fn literal(l: *mut lua_State, arg: c_int, out: &mut Buffer) -> Result<(), c_int> {
        let s = unsafe { &mut *l };
        let v = s.stack_value(arg).unwrap_or(TValue::NIL);
        match v.tt & 15 {
            LUA_TSTRING => quoted(s, out, Text(v).bytes()),
            LUA_TNUMBER => {
                if let Some(i) = v.as_integer() {
                    if i == i64::MIN {
                        return out.append(s, b"0x8000000000000000");
                    }
                    let mut digits = [0; 64];
                    let n = v.luaO_tostringbuff(&mut digits).unwrap();
                    return out.append(s, &digits[..n]);
                }
                let x = v.number().unwrap();
                if x.is_nan() {
                    return out.append(s, b"(0/0)");
                }
                if x == f64::INFINITY {
                    return out.append(s, b"1e9999");
                }
                if x == f64::NEG_INFINITY {
                    return out.append(s, b"-1e9999");
                }
                let start = out.used;
                numeric(
                    s,
                    out,
                    &Field {
                        modifiers: b"",
                        code: b'a',
                    },
                    Number::Float(x),
                )?;
                // Lua literals require a dot even when %a uses a locale radix.
                let n = out.used;
                let after_digit = start + 3 + usize::from(x.is_sign_negative());
                let digits = &mut out.data()[after_digit..n];
                if let Some(point) = digits.first_mut()
                    && *point != b'p'
                {
                    *point = b'.';
                }
                Ok(())
            }
            LUA_TNIL | LUA_TBOOLEAN => unsafe {
                text(
                    l,
                    arg,
                    &Field {
                        modifiers: b"",
                        code: b's',
                    },
                    out,
                )
            },
            _ => Err(Op::Format.arg_error(s, arg, "value has no literal form")),
        }
    }

    pub(super) unsafe fn format(l: *mut lua_State, mut rest: &[u8]) -> Results {
        let s = unsafe { &mut *l };
        let top = (s.top - s.base) as c_int;
        let mut out = Buffer::new(s, 0)?;
        let mut arg = 1;
        while let Some(mark) = rest.iter().position(|&c| c == b'%') {
            let s = unsafe { &mut *l };
            out.append(s, &rest[..mark])?;
            rest = &rest[mark + 1..];
            if rest.first() == Some(&b'%') {
                out.append(s, b"%")?;
                rest = &rest[1..];
                continue;
            }
            arg += 1;
            if arg > top {
                return Err(Op::Format.arg_error(s, arg, "no value"));
            }
            let field = Field::parse(s, &mut rest)?;
            let value = match field.code {
                b'c' => {
                    field.validate(s, b"-", false)?;
                    Number::Char(Op::Format.integer(s, arg)? as c_int)
                }
                b'd' | b'i' => {
                    let n = Op::Format.integer(s, arg)?;
                    field.validate(s, b"-+0 ", true)?;
                    Number::Signed(n)
                }
                b'u' | b'o' | b'x' | b'X' => {
                    let n = Op::Format.integer(s, arg)?;
                    field.validate(s, if field.code == b'u' { b"-0" } else { b"-#0" }, true)?;
                    Number::Unsigned(n as u64)
                }
                b'f' | b'e' | b'E' | b'g' | b'G' => {
                    let n = Op::Format.number(s, arg)?;
                    field.validate(s, b"-+#0 ", true)?;
                    Number::Float(n)
                }
                b'a' | b'A' => {
                    field.validate(s, b"-+#0 ", true)?;
                    Number::Float(Op::Format.number(s, arg)?)
                }
                b'p' => {
                    let layout = field.validate(s, b"-", false)?;
                    let p = pointer(s.stack_value(arg).unwrap());
                    if p.is_null() {
                        layout.text(s, &mut out, b"(null)")?;
                        continue;
                    }
                    Number::Pointer(p)
                }
                b'q' => {
                    if !field.modifiers.is_empty() {
                        return Err(error(s, b"specifier '%q' cannot have modifiers"));
                    }
                    unsafe { literal(l, arg, &mut out) }?;
                    continue;
                }
                b's' => {
                    unsafe { text(l, arg, &field, &mut out) }?;
                    continue;
                }
                _ => return Err(field.invalid(s, false)),
            };
            numeric(s, &mut out, &field, value)?;
        }
        let s = unsafe { &mut *l };
        out.append(s, rest)?;
        push_bytes(s, out.contents())
    }
}

mod binary {
    fn max_alignment() -> usize {
        #[cfg(feature = "c-api")]
        unsafe {
            rs_string_maxalign
        }
        #[cfg(not(feature = "c-api"))]
        {
            crate::libs::lbuffer::MAX_ALIGNMENT
        }
    }
    use super::*;
    use std::ffi::{c_long, c_short};

    // LUAI_MAXALIGN includes C long double, which Rust does not expose.
    unsafe extern "C" {
        #[cfg(feature = "c-api")]
        static rs_string_maxalign: usize;
    }

    const NATIVE: bool = cfg!(target_endian = "little");
    const MAX: usize = isize::MAX as usize;
    const WORD: usize = size_of::<lua_Integer>();

    #[derive(Clone, Copy, PartialEq)]
    enum Kind {
        Integer(bool),
        Float,
        Fixed,
        Sized,
        Zero,
        Padding,
        Align,
        Config,
    }

    struct Format<'a> {
        rest: &'a [u8],
        little: bool,
        alignment: usize,
        op: Op,
    }

    impl<'a> Format<'a> {
        fn new(op: Op, fmt: &'a [u8]) -> Self {
            // The pack family treats the format as a C string.
            let rest = fmt.split(|&c| c == 0).next().unwrap_or_default();
            Self {
                rest,
                little: NATIVE,
                alignment: 1,
                op,
            }
        }

        fn digits(&mut self) -> Option<usize> {
            if !self.rest.first().is_some_and(u8::is_ascii_digit) {
                return None;
            }
            let mut n = 0;
            while let Some(&b @ b'0'..=b'9') = self.rest.first() {
                if n > (MAX - 9) / 10 {
                    break;
                }
                n = n * 10 + usize::from(b - b'0');
                self.rest = &self.rest[1..];
            }
            Some(n)
        }

        fn width(&mut self, s: &mut lua_State, default: usize) -> Result<usize, c_int> {
            let n = self.digits().unwrap_or(default);
            if (1..=16).contains(&n) {
                Ok(n)
            } else {
                Err(error(
                    s,
                    format!("integral size ({n}) out of limits [1,16]").as_bytes(),
                ))
            }
        }

        fn option(&mut self, s: &mut lua_State) -> Result<(Kind, usize), c_int> {
            let byte = self.rest[0];
            self.rest = &self.rest[1..];
            let signed = byte.is_ascii_lowercase();
            match byte {
                b'b' | b'B' => return Ok((Kind::Integer(signed), 1)),
                b'h' | b'H' => return Ok((Kind::Integer(signed), size_of::<c_short>())),
                b'l' | b'L' => return Ok((Kind::Integer(signed), size_of::<c_long>())),
                b'j' | b'J' => return Ok((Kind::Integer(signed), WORD)),
                b'T' => return Ok((Kind::Integer(false), size_of::<usize>())),
                b'i' | b'I' => {
                    return Ok((Kind::Integer(signed), self.width(s, size_of::<c_int>())?));
                }
                b'f' => return Ok((Kind::Float, size_of::<f32>())),
                b'n' | b'd' => return Ok((Kind::Float, size_of::<f64>())),
                b'c' => {
                    let width = self
                        .digits()
                        .ok_or_else(|| error(s, b"missing size for format option 'c'"))?;
                    return Ok((Kind::Fixed, width));
                }
                b's' => return Ok((Kind::Sized, self.width(s, size_of::<usize>())?)),
                b'z' => return Ok((Kind::Zero, 0)),
                b'x' => return Ok((Kind::Padding, 1)),
                b'X' => return Ok((Kind::Align, 0)),
                b' ' => {}
                b'<' => self.little = true,
                b'>' => self.little = false,
                b'=' => self.little = NATIVE,
                b'!' => {
                    self.alignment = self.width(s, max_alignment())?;
                }
                _ => {
                    let mut msg = *b"invalid format option '?'";
                    msg[msg.len() - 2] = byte;
                    return Err(error(s, &msg));
                }
            }
            Ok((Kind::Config, 0))
        }

        // X consumes exactly one additional option, including its width,
        // and uses only its alignment. The default is byte alignment.
        fn details(
            &mut self,
            s: &mut lua_State,
            pos: usize,
        ) -> Result<(Kind, usize, usize), c_int> {
            let (kind, size) = self.option(s)?;
            let alignment = match kind {
                Kind::Fixed => 0,
                Kind::Align => {
                    let (k, align) = if self.rest.is_empty() {
                        (Kind::Config, 0)
                    } else {
                        self.option(s)?
                    };
                    if align == 0 || k == Kind::Fixed {
                        return Err(self
                            .op
                            .arg_error(s, 1, "invalid next option for option 'X'"));
                    }
                    align
                }
                _ => size,
            };
            let align = alignment.min(self.alignment).max(1);
            if !align.is_power_of_two() {
                return Err(self
                    .op
                    .arg_error(s, 1, "format asks for alignment not power of 2"));
            }
            Ok((kind, size, pos.wrapping_neg() & (align - 1)))
        }
    }

    fn write(dst: &mut [u8], n: i64, signed: bool, little: bool) {
        // Sign-extend signed values and zero-extend unsigned values to
        // the largest supported width before truncating to the field.
        let word = if signed {
            i128::from(n)
        } else {
            i128::from(n as u64)
        };
        dst.copy_from_slice(&word.to_le_bytes()[..dst.len()]);
        if !little {
            dst.reverse();
        }
    }

    fn read(s: &mut lua_State, src: &[u8], signed: bool, little: bool) -> Result<i64, c_int> {
        let n = src.len();
        let mut bytes = [0; 16];
        bytes[..n].copy_from_slice(src);
        if !little {
            bytes[..n].reverse();
        }
        if signed && bytes[n - 1] >= 128 {
            bytes[n..].fill(255);
        }
        let full = i128::from_le_bytes(bytes);
        let result = if signed {
            i64::try_from(full)
        } else {
            u64::try_from(full).map(|v| v as i64)
        };
        result.map_err(|_| {
            error(
                s,
                format!("{n}-byte integer does not fit into Lua Integer").as_bytes(),
            )
        })
    }

    pub(super) fn pack(s: &mut lua_State, op: Op, bytes: &[u8]) -> Results {
        let mut fmt = Format::new(op, bytes);
        let mut out = Buffer::new(s, 0)?;
        let (mut pos, mut arg) = (0, 1);
        while !fmt.rest.is_empty() {
            let (kind, size, pad) = fmt.details(s, pos)?;
            if op == Op::Packsize {
                if matches!(kind, Kind::Sized | Kind::Zero) {
                    return Err(op.arg_error(s, 1, "variable-length format"));
                }
                if size + pad > MAX - pos {
                    return Err(op.arg_error(s, 1, "format result too large"));
                }
                pos += size + pad;
                continue;
            }
            if size + pad > MAX - pos {
                return Err(op.arg_error(s, arg, "result too long"));
            }
            out.extend(s, pad)?.fill(0);
            if !matches!(kind, Kind::Padding | Kind::Align | Kind::Config) {
                arg += 1;
            }
            match kind {
                Kind::Integer(signed) => {
                    let n = op.integer(s, arg)?;
                    if size < WORD {
                        let bits = 8 * size;
                        if signed {
                            let limit = 1i64 << (bits - 1);
                            if !(-limit..limit).contains(&n) {
                                return Err(op.arg_error(s, arg, "integer overflow"));
                            }
                        } else if (n as u64) >= 1u64 << bits {
                            return Err(op.arg_error(s, arg, "unsigned overflow"));
                        }
                    }
                    write(out.extend(s, size)?, n, signed, fmt.little);
                }
                Kind::Float => {
                    let n = op.number(s, arg)?;
                    let bits = if size == 4 {
                        i64::from((n as f32).to_bits())
                    } else {
                        n.to_bits() as i64
                    };
                    write(out.extend(s, size)?, bits, false, fmt.little);
                }
                Kind::Fixed | Kind::Sized | Kind::Zero => {
                    let text = op.text(s, arg)?;
                    let str = text.bytes();
                    match kind {
                        Kind::Fixed => {
                            if str.len() > size {
                                return Err(op.arg_error(s, arg, "string longer than given size"));
                            }
                            let dst = out.extend(s, size)?;
                            dst[..str.len()].copy_from_slice(str);
                            dst[str.len()..].fill(0);
                        }
                        Kind::Sized => {
                            if size < WORD && (str.len() as u64) >= 1u64 << (size * 8) {
                                return Err(op.arg_error(
                                    s,
                                    arg,
                                    "string length does not fit in given size",
                                ));
                            }
                            write(out.extend(s, size)?, str.len() as i64, false, fmt.little);
                            out.append(s, str)?;
                        }
                        Kind::Zero => {
                            if str.contains(&0) {
                                return Err(op.arg_error(s, arg, "string contains zeros"));
                            }
                            out.append(s, str)?;
                            out.append(s, &[0])?;
                        }
                        _ => unreachable!(),
                    }
                }
                Kind::Padding => out.append(s, &[0])?,
                Kind::Align | Kind::Config => {}
            }
            pos = out.used;
        }
        if op == Op::Packsize {
            s.push(TValue::integer(pos as i64));
            Ok(1)
        } else {
            push_bytes(s, out.contents())
        }
    }

    pub(super) fn unpack(s: &mut lua_State, bytes: &[u8]) -> Results {
        let op = Op::Unpack;
        let mut fmt = Format::new(op, bytes);
        let input = op.text(s, 2)?;
        let src = input.bytes();
        let mut pos = initial(op.optional(s, 3, 1)?, src.len());
        if pos > src.len() {
            return Err(op.arg_error(s, 3, "initial position out of string"));
        }
        let top = s.top;
        while !fmt.rest.is_empty() {
            let (kind, size, pad) = fmt.details(s, pos)?;
            if size + pad > src.len() - pos {
                return Err(op.arg_error(s, 2, "data string too short"));
            }
            pos += pad;
            let data = &src[pos..pos + size];
            pos += size;
            if !s.reserve(2) {
                return Err(error(s, b"stack overflow (too many results)"));
            }
            match kind {
                Kind::Integer(signed) => {
                    let n = read(s, data, signed, fmt.little)?;
                    s.push(TValue::integer(n));
                }
                Kind::Float => {
                    let bits = read(s, data, false, fmt.little)?;
                    let n = if size == 4 {
                        f64::from(f32::from_bits(bits as u32))
                    } else {
                        f64::from_bits(bits as u64)
                    };
                    s.push(TValue::float(n));
                }
                Kind::Fixed => {
                    push_bytes(s, data)?;
                }
                Kind::Sized => {
                    let len = read(s, data, false, fmt.little)? as u64;
                    if len > (src.len() - pos) as u64 {
                        return Err(op.arg_error(s, 2, "data string too short"));
                    }
                    push_bytes(s, &src[pos..pos + len as usize])?;
                    pos += len as usize;
                }
                Kind::Zero => {
                    let n = src[pos..]
                        .iter()
                        .position(|&c| c == 0)
                        .ok_or_else(|| op.arg_error(s, 2, "unfinished string for format 'z'"))?;
                    push_bytes(s, &src[pos..pos + n])?;
                    pos += n + 1;
                }
                Kind::Padding | Kind::Align | Kind::Config => {}
            }
        }
        s.push(TValue::integer(pos as i64 + 1));
        Ok((s.top - top) as c_int)
    }
}

unsafe fn arithmetic(l: *mut lua_State, op: Op, code: u8) -> Results {
    let s = unsafe { &mut *l };
    let x = s.stack_value(1).unwrap_or(TValue::NIL);
    let y = s.stack_value(2).unwrap_or(TValue::NIL);
    if let (Some(a), Some(b)) = (x.numeric(), y.numeric()) {
        match luaO_rawarith(code, a, b) {
            Ok(Some(v)) => {
                s.push(v);
                return Ok(1);
            }
            Ok(None) => {}
            Err(msg) => return Err(error(s, msg)),
        }
    }
    // Avoid calling the string metamethod recursively for another string.
    let event = if code == OP_UNM {
        TM_UNM
    } else {
        TM_ADD + usize::from(code - OP_ADD)
    };
    if y.tt & 15 != LUA_TSTRING
        && let Some(f) = s.luaT_gettmbyobj(y, event)
    {
        let result = unsafe { luaT_callTM(l, f, &[x, y], true) }?;
        unsafe { (*l).push(result) };
        return Ok(1);
    }
    let kind = |v: TValue| type_name((v.tt & 15).into()).to_string_lossy();
    let msg = format!(
        "attempt to {} a '{}' with a '{}'",
        &op.name()[2..],
        kind(x),
        kind(y)
    );
    Err(error(s, msg.as_bytes()))
}

unsafe fn evaluate(l: *mut lua_State, op: Op) -> Results {
    if let Some(code) = op.arithmetic() {
        return unsafe { arithmetic(l, op, code) };
    }
    let s = unsafe { &mut *l };
    match op {
        Op::Char => return chr(s),
        Op::Dump => return dump(s),
        _ => {}
    }
    let input = op.text(s, 1)?;
    let bytes = input.bytes();
    match op {
        Op::Byte => byte(s, bytes),
        Op::Sub => {
            let part = interval(s, op, bytes)?;
            push_bytes(s, part)
        }
        Op::Len => {
            s.push(TValue::integer(bytes.len() as i64));
            Ok(1)
        }
        Op::Lower | Op::Upper | Op::Reverse => transform(s, op, bytes.len()),
        Op::Rep => rep(s, bytes.len()),
        Op::Format => unsafe { formatting::format(l, bytes) },
        Op::Pack | Op::Packsize => binary::pack(s, op, bytes),
        Op::Unpack => binary::unpack(s, bytes),
        Op::Find | Op::Match => pattern::search(s, op, bytes),
        Op::Gmatch => pattern::gmatch(s, &input),
        Op::Gsub => unsafe { pattern::gsub(l, &input) },
        _ => unreachable!(),
    }
}

fn register(s: &mut lua_State) -> Option<()> {
    let lib = s.create_table::<true>(0, FUNCTIONS.len() - 8)?;
    s.push(lib);
    let meta = s.create_table::<true>(0, 9)?;
    s.push(meta);
    let set = |s: &mut lua_State, into: TValue, key: &str, value: TValue| {
        let k = s.api_string(key.as_bytes())?;
        unsafe { (*into.table()?).luaH_set(s.alloc, k, value)? };
        s.heap.barrier(k);
        s.heap.barrier(value);
        Some(())
    };
    for &(op, callback) in FUNCTIONS {
        let f = s.luaF_newCclosure(callback, 0)?;
        let t = if op.arithmetic().is_some() { meta } else { lib };
        set(s, t, op.name(), f)?;
    }
    set(s, meta, "__index", lib)?;
    let dummy = s.api_string(b"")?;
    s.set_metatable(dummy, meta);
    s.top -= 1;
    s.luaC_checkGC();
    Some(())
}

#[cfg_attr(feature = "c-api", unsafe(no_mangle))]
pub(super) unsafe extern "C" fn rs_string_open(l: *mut lua_State) -> c_int {
    let l = crate::core::active::resolve(l);
    let s = unsafe { &mut *l };
    if register(s).is_some() { 1 } else { -memory(s) }
}
