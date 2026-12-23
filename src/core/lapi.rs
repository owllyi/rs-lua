//! C API contracts apply to indices, stack space and the lifetime of L.
//! Any borrow of L ends before calling a re-entrant host function.
use super::lstate::lua_State;
use crate::core::string_view;
use crate::defs::lobject::TValue;
use crate::ffi::lua::*;
use std::ffi::{c_int, c_void};

#[cfg(any(feature = "c-api", not(feature = "rust-api")))]
#[unsafe(no_mangle)]
unsafe extern "C" fn rs_pushcclosure(l: *mut lua_State, f: lua_CFunction, n: c_int) -> c_int {
    let l = crate::core::active::resolve(l);
    let s = unsafe { &mut *l };
    if let Some(v) = s.try_alloc(|s| s.luaF_newCclosure(f, n as u8)) {
        s.push(v);
        if n > 0 {
            s.luaC_checkGC()
        }
        0
    } else {
        s.push(s.heap.memerrmsg);
        4
    }
}

use std::ffi::c_char;

// Read the pointer only after the stack owns the string and the GC
// step (including any finalizers) has returned. No borrow crosses GC.
pub(crate) fn push_string_result(s: &mut lua_State, v: TValue) -> *const c_char {
    s.push(v);
    if s.gc_due() {
        return finish_string_gc(s);
    }
    s.stack_string(-1).expect("pushed string").as_ptr().cast()
}

#[cold]
fn finish_string_gc(s: &mut lua_State) -> *const c_char {
    s.luaC_checkGC();
    s.string_at(-1).expect("pushed string").as_ptr().cast()
}

fn finish_string(s: &mut lua_State, value: Option<TValue>) -> *const c_char {
    let Some(v) = value else {
        s.push(s.heap.memerrmsg);
        return std::ptr::null();
    };
    push_string_result(s, v)
}

#[cfg(any(feature = "c-api", not(feature = "rust-api")))]
#[unsafe(no_mangle)]
unsafe extern "C" fn rs_pushlstring(
    l: *mut lua_State,
    data: *const c_char,
    len: usize,
) -> *const c_char {
    let l = crate::core::active::resolve(l);
    let bytes = if len == 0 {
        &[]
    } else {
        unsafe { std::slice::from_raw_parts(data.cast(), len) }
    };
    let s = unsafe { &mut *l };
    let value = s.api_string(bytes);
    finish_string(s, value)
}

#[cfg(any(feature = "c-api", not(feature = "rust-api")))]
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn rs_pushexternalstring(
    l: *mut lua_State,
    data: *const c_char,
    len: usize,
    owner: Option<lua_Alloc>,
    ud: *mut c_void,
) -> *const c_char {
    let l = crate::core::active::resolve(l);
    unsafe { rs_pushexternalstring_impl(l, data, len, owner, ud) }
}

pub(crate) unsafe fn rs_pushexternalstring_impl(
    l: *mut lua_State,
    data: *const c_char,
    len: usize,
    owner: Option<lua_Alloc>,
    ud: *mut c_void,
) -> *const c_char {
    let s = unsafe { &mut *l };
    // Transfer external ownership exactly once, even if the header
    // request fails on both the initial attempt and the retry.
    let value = s.try_alloc(|s| unsafe { s.luaS_extheader(data.cast(), len, owner, ud) });
    if value.is_none()
        && let Some(release) = owner
    {
        unsafe { release(ud, data.cast_mut().cast(), len + 1, 0) };
    }
    finish_string(s, value)
}

// Keep formatting, allocation and GC off the ordinary string-read path.
#[inline(never)]
pub(crate) fn number_string(s: &mut lua_State, idx: c_int, value: TValue) -> Option<TValue> {
    let mut buf = [0u8; 64];
    let n = value.luaO_tostringbuff(&mut buf)?;
    let v = s.api_string(&buf[..n])?;
    replace_at(s, idx, v);
    s.luaC_checkGC();
    Some(v)
}

#[cfg(any(feature = "c-api", not(feature = "rust-api")))]
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn rs_tolstring(
    l: *mut lua_State,
    idx: c_int,
    len: *mut usize,
    status: *mut c_int,
) -> *const c_char {
    let l = crate::core::active::resolve(l);
    unsafe { rs_tolstring_impl(l, idx, len, status) }
}

pub(crate) unsafe fn rs_tolstring_impl(
    l: *mut lua_State,
    idx: c_int,
    len: *mut usize,
    status: *mut c_int,
) -> *const c_char {
    // SAFETY: this C shim owns the active state for this call.
    let s = unsafe { &mut *l };
    let text = match s.value_with_string(idx) {
        Some((value, _)) if matches!(value.tt, LUA_TNUMBER | LUA_VNUMFLT) => {
            if number_string(s, idx, value).is_none() {
                // SAFETY: the shim always supplies a writable status slot.
                unsafe { status.write(oom(s)) };
                return std::ptr::null();
            }
            // Conversion can collect and relocate the stack.
            s.string_at(idx)
        }
        Some((_, text)) => text,
        None => None,
    };
    let (data, size) = text.map_or((std::ptr::null(), 0), |text| {
        (text.as_ptr().cast(), text.len())
    });
    if !len.is_null() {
        // SAFETY: non-null len denotes a writable, possibly uninitialized size_t.
        unsafe { len.write(size) }
    }
    data
}
// Numeric conversions and lua_copy both write through pseudo-indices.
// Keep old C closures in the remembered set until a new child is old.
#[inline]
pub(crate) fn replace_at(s: &mut lua_State, to: c_int, v: TValue) {
    if let Some(i) = s.index(to) {
        s.put(i, v)
    } else if to < LUA_REGISTRYINDEX
        && let Some(p) = s.slot(s.base - 1).c_upvalue(LUA_REGISTRYINDEX - to)
    {
        s.heap.barrier(v);
        unsafe {
            s.alloc
                .remember_write(s.slot(s.base - 1).gc_object().unwrap(), v);
            p.write(v)
        }
    }
}

pub(crate) fn oom(s: &mut lua_State) -> c_int {
    s.push(s.heap.memerrmsg);
    4
}
pub(crate) fn api_raw_put(
    s: &mut lua_State,
    t: *mut super::ltable::Table,
    k: TValue,
    v: TValue,
) -> Result<(), c_int> {
    if k.tt == LUA_TNIL || k.number().is_some_and(f64::is_nan) {
        let reason = if k.tt == LUA_TNIL {
            b"table index is nil"
        } else {
            b"table index is NaN"
        };
        // Preserve the bytecode location when the assignment was a VM
        // instruction. The failed operation will never touch the table again.
        #[cfg(any(feature = "c-api", feature = "rust-api"))]
        if s.calls.frame().limit() != 0 {
            return Err(super::lvm::runtime::error(s, reason));
        }
        // A forwarded table may be reachable only through a weak reference.
        let top = s.top;
        s.push(unsafe { TValue::object(t.cast()) });
        let msg = s.api_string(reason);
        s.top = top;
        let msg = msg.ok_or_else(|| oom(s))?;
        s.push(msg);
        return Err(LUA_ERRRUN);
    }
    // A long-tagged string with a short length is external. Intern it
    // only at insertion, after __newindex has seen the original argument.
    // A replacement preserves the existing key and its storage.
    let k = if k.tt == (LUA_VLNGSTR | 64)
        && let Some(p) = k.string()
        && unsafe {
            string_view(p).len() <= super::lstring::MAXSHORTLEN && (*t).luaH_get(k).tt == LUA_TNIL
        } {
        let top = s.top;
        s.push(unsafe { TValue::object(t.cast()) });
        s.push(k);
        let interned = s.api_string(unsafe { string_view(p).as_bytes() });
        s.top = top;
        interned.ok_or_else(|| oom(s))?
    } else {
        k
    };
    unsafe { s.api_set(t, k, v) }.ok_or_else(|| oom(s))?;
    s.heap.barrier(k);
    s.heap.barrier(v);
    Ok(())
}

#[cfg(any(feature = "c-api", not(feature = "rust-api")))]
#[unsafe(no_mangle)]
unsafe extern "C" fn rs_pushstring(l: *mut lua_State, p: *const c_char) -> *const c_char {
    let l = crate::core::active::resolve(l);
    let s = unsafe { &mut *l };
    if p.is_null() {
        // Unlike lua_pushnil, lua_pushstring(NULL) checks for GC debt.
        s.push(TValue::NIL);
        s.luaC_checkGC();
        return std::ptr::null();
    }
    let v = unsafe { s.luaS_new(p) };
    finish_string(s, v)
}

/// Only the C reader and buffer APIs can supply persistent storage.
#[cfg(any(feature = "c-api", not(feature = "rust-api")))]
pub(crate) unsafe fn fixed_mode(bytes: &[u8], mode: *const c_char) -> bool {
    bytes.starts_with(b"\x1b")
        && !mode.is_null()
        && unsafe { std::ffi::CStr::from_ptr(mode) }
            .to_bytes()
            .contains(&b'B')
}

impl lua_State {
    pub(crate) fn load_failure(&mut self, message: &[u8]) -> c_int {
        let Some(v) = self.api_string(message) else {
            return oom(self);
        };
        self.push(v);
        3
    }
    /// Start a direct buffer load. A callback reader has already checked
    /// GC before requesting its first piece and calls parse_buffer instead.
    pub(crate) unsafe fn load_buffer(
        &mut self,
        bytes: &[u8],
        name: *const c_char,
        mode: *const c_char,
    ) -> c_int {
        self.luaC_checkGC();
        unsafe { self.parse_buffer(bytes, name, mode) }
    }

    pub(crate) unsafe fn parse_buffer(
        &mut self,
        bytes: &[u8],
        name: *const c_char,
        mode: *const c_char,
    ) -> c_int {
        let mode = if mode.is_null() {
            &b"bt"[..]
        } else {
            unsafe { std::ffi::CStr::from_ptr(mode) }.to_bytes()
        };
        let name = if name.is_null() {
            &b"?"[..]
        } else {
            unsafe { std::ffi::CStr::from_ptr(name) }.to_bytes()
        };
        let binary = bytes.starts_with(b"\x1b");
        let kind = if binary { &b"binary"[..] } else { &b"text"[..] };
        // This path also accepts temporary buffers, e.g. from luaL_loadfilex.
        if !mode.contains(&kind[0]) || (binary && mode.contains(&b'B')) {
            return self.load_failure(
                &[
                    b"attempt to load a ",
                    kind,
                    b" chunk (mode is '",
                    mode,
                    b"')",
                ]
                .concat(),
            );
        }
        if binary {
            let parsed = super::lundump::load_runtime(self, bytes);
            return self.finish_binary(parsed, bytes.len(), name);
        }
        #[cfg(any(feature = "c-api", feature = "rust-api"))]
        let native_calls = self.co.ncalls;
        #[cfg(not(any(feature = "c-api", feature = "rust-api")))]
        let native_calls = 0;
        let (proto, error) = crate::BinaryChunk::compile_parts(bytes, name, native_calls);
        let Some(value) = self.materialize(&proto, error.as_ref().map(|e| (e, name))) else {
            return oom(self);
        };
        self.push(value);
        match error {
            None => 0,
            Some(e) if e.is_runtime() => LUA_ERRRUN,
            Some(_) => 3,
        }
    }

    /// The host must keep the chunk immutable until all objects referencing
    /// it, including strings that escaped the closure, have been collected.
    #[cfg(any(feature = "c-api", not(feature = "rust-api")))]
    pub(crate) unsafe fn load_fixed(
        &mut self,
        input: super::lundump::FixedChunk<'_>,
        name: *const c_char,
    ) -> c_int {
        let name = if name.is_null() {
            &b"?"[..]
        } else {
            unsafe { std::ffi::CStr::from_ptr(name) }.to_bytes()
        };
        let size = input.size;
        let parsed = unsafe { input.load(self) };
        self.finish_binary(parsed, size, name)
    }

    fn finish_binary(
        &mut self,
        parsed: Result<TValue, crate::ChunkError>,
        size: usize,
        name: &[u8],
    ) -> c_int {
        match parsed {
            Ok(f) => {
                self.push(f);
                0
            }
            Err(crate::ChunkError::OutOfMemory) => oom(self),
            Err(error) => {
                let source = match name {
                    [b'=' | b'@', tail @ ..] => tail,
                    [0x1b, ..] => b"binary string",
                    _ => name,
                };
                let reason = error.binary_reason(size).as_bytes();
                let message = [source, b": bad binary format (", reason, b")"].concat();
                self.load_failure(&message)
            }
        }
    }
}

#[cfg(any(feature = "c-api", feature = "rust-api"))]
unsafe extern "C" {
    #[cfg(any(feature = "c-api", not(feature = "rust-api")))]
    fn rs_write_block(
        l: *mut c_void,
        ctx: *mut c_void,
        p: *const u8,
        n: usize,
        queue: *const u8,
        used: usize,
    ) -> c_int;
}

#[cfg(any(feature = "c-api", feature = "rust-api"))]
#[cfg(any(feature = "c-api", not(feature = "rust-api")))]
#[unsafe(no_mangle)]
unsafe extern "C" fn rs_dump_stream(l: *mut lua_State, ctx: *mut c_void, strip: c_int) -> c_int {
    let l = crate::core::active::resolve(l);
    // Copy before reentry. The writer can resize the stack and trigger GC.
    let snapshot = {
        let s = unsafe { &*l };
        let Some(f) = s.value(-1).and_then(TValue::lua_closure) else {
            return -1;
        };
        let proto = unsafe { (*f).prototype };
        unsafe { (*proto).snapshot(strip != 0) }
    };
    // Pack short blocks on this side of the ABI. Every record has a
    // one-byte length, including non-null empty line vectors.
    let mut queue = [0u8; 128];
    let mut used = 0;
    let mut status = LUA_OK;
    let write = |block: &[u8], flush: bool| {
        if !flush && block.len() < queue.len() - used {
            queue[used] = block.len() as u8;
            used += 1;
            let end = used + block.len();
            if let [byte] = block {
                queue[used] = *byte;
            } else {
                queue[used..end].copy_from_slice(block);
            }
            used = end;
        } else {
            // Both buffers stay live until C catches any writer error.
            status = unsafe {
                rs_write_block(
                    l.cast(),
                    ctx,
                    block.as_ptr(),
                    block.len(),
                    queue.as_ptr(),
                    used,
                )
            };
            used = 0;
        }
        (status == LUA_OK).then_some(())
    };
    if unsafe { super::ldump::encode_host(l, write, &snapshot, strip != 0) }.is_none() {
        if status != LUA_OK {
            return status;
        }
        return super::lvm::runtime::memory(unsafe { &mut *l });
    }
    // Drain trailing records and send EOF in the same protected frame.
    status = unsafe { rs_write_block(l.cast(), ctx, std::ptr::null(), 0, queue.as_ptr(), used) };
    status
}

#[cfg(any(feature = "c-api", not(feature = "rust-api")))]
#[unsafe(no_mangle)]
unsafe extern "C" fn rs_arith(l: *mut lua_State, op: c_int) -> c_int {
    let l = crate::core::active::resolve(l);
    use crate::defs::lopcodes::*;
    let s = unsafe { &mut *l };
    let y = s.slot(s.top - 1);
    #[cfg(any(feature = "c-api", feature = "rust-api"))]
    let event = super::ltm::TM_ADD + op as usize;
    let unary = op >= 12;
    let x = if unary { y } else { s.slot(s.top - 2) };
    let op = match op {
        12 => OP_UNM,
        13 => OP_BNOT,
        _ => OP_ADD + op as u8,
    };
    let reason = match super::lobject::luaO_rawarith(op, x, y) {
        Ok(Some(v)) => {
            if !unary {
                s.top -= 1
            }
            s.put(s.top - 1, v);
            return 0;
        }
        #[cfg(any(feature = "c-api", feature = "rust-api"))]
        Ok(None) => match unsafe { super::ltm::luaT_trybinTM(l, x, y, event) } {
            Ok(v) => {
                let s = unsafe { &mut *l };
                s.top -= usize::from(!unary);
                s.put(s.top - 1, v);
                return LUA_OK;
            }
            Err(rc) => return rc,
        },
        #[cfg(not(any(feature = "c-api", feature = "rust-api")))]
        Ok(None) => &b"unsupported arithmetic metamethod"[..],
        Err(msg) => msg,
    };
    let Some(msg) = s.api_string(reason) else {
        return oom(s);
    };
    s.push(msg);
    2
}

pub(crate) fn type_name(tag: c_int) -> &'static std::ffi::CStr {
    match tag {
        -1 => c"no value",
        0 => c"nil",
        1 => c"boolean",
        2 | 7 => c"userdata",
        3 => c"number",
        4 => c"string",
        5 => c"table",
        6 => c"function",
        8 => c"thread",
        _ => c"unknown",
    }
}

#[cfg(any(feature = "c-api", feature = "rust-api"))]
#[cfg(any(feature = "c-api", not(feature = "rust-api")))]
#[unsafe(no_mangle)]
unsafe extern "C" fn rs_concat(l: *mut lua_State, n: c_int) -> c_int {
    let l = crate::core::active::resolve(l);
    let s = unsafe { &mut *l };
    let start = s.top - n as usize;
    match unsafe { super::lvm::runtime::concat_api(l, start, n as usize) } {
        Ok(()) => LUA_OK,
        Err(status) => status,
    }
}

#[cfg(any(feature = "c-api", feature = "rust-api"))]
#[cfg(any(feature = "c-api", not(feature = "rust-api")))]
#[unsafe(no_mangle)]
unsafe extern "C" fn rs_compare(
    l: *mut lua_State,
    a: c_int,
    b: c_int,
    op: c_int,
    result: *mut c_int,
) -> c_int {
    let l = crate::core::active::resolve(l);
    let s = unsafe { &*l };
    let cmp = if let (Some(x), Some(y)) = (s.value(a), s.value(b)) {
        if op == 0 {
            unsafe { super::ltm::luaV_equalobj(l, x, y) }
        } else {
            unsafe { super::ltm::luaV_order(l, x, y, op == 2) }
        }
    } else {
        Ok(false)
    };
    match cmp {
        Ok(v) => {
            unsafe { result.write(v.into()) };
            LUA_OK
        }
        Err(rc) => rc,
    }
}

#[cfg(any(feature = "c-api", feature = "rust-api"))]
#[cfg(any(feature = "c-api", not(feature = "rust-api")))]
#[unsafe(no_mangle)]
unsafe extern "C" fn rs_len(l: *mut lua_State, idx: c_int) -> c_int {
    let l = crate::core::active::resolve(l);
    let v = unsafe { (*l).value(idx) }.unwrap_or(TValue::NIL);
    match unsafe { super::ltm::luaV_objlen(l, v) } {
        Ok(len) => {
            unsafe { (*l).push(len) };
            LUA_OK
        }
        Err(rc) => rc,
    }
}
#[cfg(any(feature = "c-api", feature = "rust-api"))]
#[cfg(any(feature = "c-api", not(feature = "rust-api")))]
#[unsafe(no_mangle)]
unsafe extern "C" fn rs_settop(l: *mut lua_State, idx: c_int) -> c_int {
    let l = crate::core::active::resolve(l);
    let s = unsafe { &mut *l };
    let new = if idx < 0 {
        // The stack fits in isize. A negative adjustment cannot increase
        // top, and the signed comparison also rejects underflow.
        let new = s.top as isize + (idx + 1) as isize;
        assert!(new >= s.base as isize);
        new as usize
    } else {
        let new = s.base + idx as usize;
        if new > s.top {
            return unsafe { finish_settop(l, new) };
        }
        new
    };
    if new > s.tbclist() && s.openupval.is_null() {
        // Both forms of idx already establish base <= new <= top. No
        // slots to initialize, close or detach when shrinking here.
        #[cfg(feature = "vm-profile")]
        if new < s.top {
            count_vm!(StackShrink);
        }
        s.top = new;
        return LUA_OK;
    }
    unsafe { finish_settop(l, new) }
}
#[cfg(any(feature = "c-api", feature = "rust-api"))]
#[inline(never)]
#[cfg(any(feature = "c-api", not(feature = "rust-api")))]
unsafe fn finish_settop(l: *mut lua_State, new: usize) -> c_int {
    let s = unsafe { &mut *l };
    if new <= s.tbclist()
        && let Err(status) =
            unsafe { super::lfunc::luaF_close(l, new, crate::core::lfunc::CloseMode::KeepTop) }
    {
        return status;
    }
    unsafe { (*l).set_top(new) };
    LUA_OK
}
#[cfg(any(feature = "c-api", feature = "rust-api"))]
#[cfg(any(feature = "c-api", not(feature = "rust-api")))]
#[unsafe(no_mangle)]
unsafe extern "C" fn rs_toclose(l: *mut lua_State, idx: c_int) -> c_int {
    let l = crate::core::active::resolve(l);
    let s = unsafe { &mut *l };
    let slot = s.index(idx).expect("valid stack slot");
    s.luaF_newtbcupval(slot, None).err().unwrap_or(LUA_OK)
}
#[cfg(any(feature = "c-api", feature = "rust-api"))]
#[cfg(any(feature = "c-api", not(feature = "rust-api")))]
#[unsafe(no_mangle)]
unsafe extern "C" fn rs_closeslot(l: *mut lua_State, idx: c_int) -> c_int {
    let l = crate::core::active::resolve(l);
    let s = unsafe { &mut *l };
    let slot = s.index(idx).expect("valid stack slot");
    assert_eq!(slot, s.tbclist());
    if let Err(rc) =
        unsafe { super::lfunc::luaF_close(l, slot, crate::core::lfunc::CloseMode::KeepTop) }
    {
        return rc;
    }
    unsafe { (*l).put(slot, TValue::NIL) };
    LUA_OK
}
