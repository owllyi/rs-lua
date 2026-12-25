//! The host owns luaL_Buffer. Its stack slot starts as a placeholder and
//! becomes a to-be-closed userdata before the first external allocation.
use crate::core::GcRequest;
use crate::core::string_view;
use crate::{
    core::{
        lapi::{api_raw_put, rs_pushexternalstring_impl},
        lfunc::luaF_close,
        lstate::lua_State,
        ltm::{luaV_get, luaV_set},
        luserdata::Udata,
        lvm::runtime::{error, memory},
    },
    defs::lobject::{TValue, Value},
    ffi::lua::*,
};
use std::{
    ffi::{c_int, c_void},
    mem::MaybeUninit,
    ptr,
};

type Lua<T> = Result<T, c_int>;
pub(super) const LUAL_BUFFERSIZE: usize = 16 * size_of::<*mut c_void>() * size_of::<lua_Number>();
const MAX_SIZE: usize = lua_Integer::MAX as usize;

// C adds the caller location with luaL_error after Rust has returned.
const TOO_LARGE: c_int = -1;

// The supported Linux x86-64 Lua SDK includes long double in LUAI_MAXALIGN.
// tools/abi.py checks the size, alignment and nested offsets against both SDKs.
#[repr(C, align(16))]
struct Initial {
    b: [MaybeUninit<u8>; LUAL_BUFFERSIZE],
}

// A bare '!' in string.pack uses this same SDK alignment.
#[cfg(not(feature = "c-api"))]
pub(super) const MAX_ALIGNMENT: usize = align_of::<Initial>();

#[repr(C)]
struct luaL_Buffer {
    b: *mut u8,
    size: usize,
    n: usize,
    L: *mut lua_State,
    init: Initial,
}

#[repr(C)]
struct UBox {
    data: *mut u8,
    size: usize,
}

impl UBox {
    const EMPTY: Self = Self {
        data: ptr::null_mut(),
        size: 0,
    };

    // Raw external memory is outside the GC allocator's accounting. Once
    // transferred, its owner will also call this exact host function directly.
    fn resize(&mut self, s: &mut lua_State, size: usize) -> Lua<*mut u8> {
        if self.size != size {
            let alloc = s.allocator();
            let data = unsafe { (alloc.f)(alloc.ud, self.data.cast(), self.size, size) };
            if data.is_null() && size != 0 {
                // Preserve the previous allocation until __close runs.
                return Err(memory(s));
            }
            self.data = data.cast();
            self.size = size;
        }
        Ok(self.data)
    }
}

fn box_at(s: &lua_State, slot: usize) -> Option<*mut UBox> {
    let p = s.slot(slot).userdata()?;
    unsafe { (Udata::len(p) == size_of::<UBox>()).then(|| Udata::data(p).cast()) }
}

// __close and __gc share one idempotent, allocation-free callback.
unsafe extern "C" fn box_gc(l: *mut lua_State) -> c_int {
    let s = unsafe { &mut *l };
    if s.top_index() > s.base_index()
        && let Some(p) = box_at(s, s.base_index())
    {
        let _ = unsafe { (*p).resize(s, 0) };
    }
    0
}

unsafe fn box_metatable(l: *mut lua_State) -> Lua<TValue> {
    const KEY: &[u8] = b"_UBOX*";
    let s = unsafe { &mut *l };
    let registry = s.registry();
    let key = s.api_string(KEY).ok_or_else(|| memory(s))?;
    // A missing registry entry leaves no other reference to this key.
    s.push(key);
    let cached = unsafe { luaV_get(l, registry, key) }?;
    let s = unsafe { &mut *l };
    if cached.tt != LUA_TNIL {
        s.pop_slots(1);
        return Ok(cached);
    }
    let mt = s.create_table::<true>(0, 2).ok_or_else(|| memory(s))?;
    s.push(mt);
    let f = s.luaF_newCclosure(box_gc, 0).ok_or_else(|| memory(s))?;
    for name in [b"__gc".as_slice(), b"__close"] {
        let k = s.api_string(name).ok_or_else(|| memory(s))?;
        api_raw_put(s, mt.table().unwrap(), k, f)?;
    }
    // Publish only a complete metatable. Registry metamethods can move
    // the stack or run the collector, so keep MT rooted until the write.
    unsafe { luaV_set(l, registry, key, mt) }?;
    unsafe { (*l).pop_slots(2) };
    Ok(mt)
}

unsafe fn new_box(l: *mut lua_State, slot: usize) -> Lua<*mut UBox> {
    let s = unsafe { &mut *l };
    // Leave space for the error object and a close call even if the host
    // rejects all future growth. Reserve a nested call record as well.
    // Value-stack growth keeps Lua's no-emergency-retry contract.
    if !s.api_reserve(LUA_MINSTACK + 6) {
        return Err(memory(s));
    }
    s.reserve_call().ok_or_else(|| memory(s))?;
    let ud = s
        .try_alloc(|s| s.luaS_newudata(size_of::<UBox>(), 0))
        .ok_or_else(|| memory(s))?;
    s.put(slot, ud);
    let p = box_at(s, slot).unwrap();
    unsafe { p.write(UBox::EMPTY) };
    s.luaC_checkGC();
    let mt = unsafe { box_metatable(l) }?;
    let s = unsafe { &mut *l };
    s.set_metatable(ud, mt);
    s.luaF_newtbcupval(slot, None)?;
    Ok(p)
}

// Keep raw access to the host struct. The initial bytes are uninitialized,
// and the self-referential b field may point into init for the whole call.
pub(super) struct Buffer(*mut luaL_Buffer);

/// Keep the self-referential buffer at one address until pushresult.
/// A failing native call unwinds the box via its ordinary __close slot.
/// The caller owns the active Lua frame and must leave the buffer slot
/// on top on success. Never enter a throwing C shim from Rust here.
pub(super) unsafe fn with_buffer(
    l: *mut lua_State,
    fill: impl FnOnce(&mut Buffer) -> Lua<()>,
) -> Lua<()> {
    unsafe {
        with_buffer_or(l, |buffer| {
            fill(buffer)?;
            Ok(None::<()>)
        })
    }?;
    Ok(())
}

/// On a search hit, return a separate value and let the C frame close
/// the scratch buffer normally. On a miss, push the buffer as a Lua string.
/// The caller keeps the same stack and ownership contract as with_buffer.
pub(super) unsafe fn with_buffer_or<R>(
    l: *mut lua_State,
    fill: impl FnOnce(&mut Buffer) -> Lua<Option<R>>,
) -> Lua<Option<R>> {
    let mut storage = MaybeUninit::uninit();
    let mut buffer = Buffer(storage.as_mut_ptr());
    unsafe { luaL_buffinit_impl(l, buffer.0) };
    match fill(&mut buffer).and_then(|result| {
        if result.is_none() {
            buffer.finish()?;
        }
        Ok(result)
    }) {
        Err(TOO_LARGE) => Err(error(unsafe { &mut *l }, b"resulting string too large")),
        result => result,
    }
}

impl Buffer {
    /// The top value is above the box. Other strings, such as a
    /// separator, are arguments below it. Do not borrow string bytes
    /// across box creation, which can run Lua and relocate the stack.
    pub(super) fn append_slot(&mut self, index: c_int) -> Lua<()> {
        let l = unsafe { (*self.0).L };
        let text = || unsafe { (*l).stack_value(index) }.and_then(TValue::string);
        let invalid = || error(unsafe { &mut *l }, b"invalid buffer value");
        let p = text().ok_or_else(invalid)?;
        let n = unsafe { string_view(p).len() };
        if n != 0 {
            let dst = self.prepare(n, index == -1)?;
            let p = text()
                .filter(|&p| unsafe { string_view(p).len() == n })
                .ok_or_else(invalid)?;
            unsafe {
                ptr::copy_nonoverlapping(string_view(p).as_ptr(), dst, n);
                (*self.0).n += n;
            }
        }
        Ok(())
    }

    fn inline(&self) -> *mut u8 {
        unsafe { (&raw mut (*self.0).init.b).cast() }
    }

    fn prepare(&mut self, extra: usize, below_value: bool) -> Lua<*mut u8> {
        let b = self.0;
        let (l, src, size, n) = unsafe { ((*b).L, (*b).b, (*b).size, (*b).n) };
        if n <= size && extra <= size - n {
            return Ok(unsafe { src.add(n) });
        }
        if n > size || n >= MAX_SIZE || extra >= MAX_SIZE - n {
            return Err(TOO_LARGE);
        }
        let grown = if size <= MAX_SIZE / 3 * 2 {
            size + size / 2
        } else {
            size
        };
        let size = grown.max(n + extra + 1);
        // luaL_addvalue keeps the value rooted even during box creation.
        let slot = unsafe { (*l).top_index() } - 1 - usize::from(below_value);
        let inline = src == self.inline();
        let p = if inline {
            unsafe { new_box(l, slot) }?
        } else {
            let s = unsafe { &mut *l };
            box_at(s, slot).ok_or_else(|| error(s, b"invalid buffer slot"))?
        };
        let data = unsafe { (*p).resize(&mut *l, size) }?;
        unsafe {
            if inline {
                ptr::copy_nonoverlapping(src, data, n);
            }
            (*b).b = data;
            (*b).size = size;
            Ok(data.add(n))
        }
    }

    /// Ensure the next append will fit and report all spare bytes. A
    /// caller borrowing input from a Lua slot must resolve it *after*
    /// this operation, since creating the buffer box can reenter Lua.
    pub(super) fn reserve(&mut self, count: usize) -> Lua<usize> {
        self.prepare(count, false)?;
        // SAFETY: prepare checked the initialized header and n <= size.
        Ok(unsafe { (*self.0).size - (*self.0).n })
    }

    fn add(&mut self, bytes: *const u8, len: usize, below_value: bool) -> Lua<()> {
        if len != 0 {
            let dst = self.prepare(len, below_value)?;
            unsafe {
                ptr::copy_nonoverlapping(bytes, dst, len);
                (*self.0).n += len;
            }
        }
        Ok(())
    }

    /// Reserve the result before borrowing any Lua argument. A grow
    /// can run Lua, so the non-allocating writer rechecks its input slots.
    pub(super) fn write_result(
        &mut self,
        size: usize,
        fill: impl FnOnce(&lua_State, &mut [u8]) -> Option<()>,
    ) -> Lua<()> {
        let dst = self.prepare(size, false)?;
        // SAFETY: prepare reserved size bytes outside the Lua stack.
        // Initialize the whole window before lending it to safe Rust.
        // The writer has no mutable state access and cannot grow the box.
        let l = unsafe { (*self.0).L };
        let complete = unsafe {
            dst.write_bytes(0, size);
            fill(&*l, std::slice::from_raw_parts_mut(dst, size))
        };
        if complete.is_none() {
            return Err(error(unsafe { &mut *l }, b"invalid buffer value"));
        }
        // SAFETY: the initialized window fits in the capacity from prepare.
        unsafe { (*self.0).n += size };
        Ok(())
    }

    /// Like luaL_buffsub, discard a previously appended suffix. No
    /// allocation or stack operation can observe the intermediate value.
    pub(super) fn remove_suffix(&mut self, count: usize) {
        // SAFETY: the buffer is initialized and the new end can only shrink.
        unsafe {
            (*self.0).n = (*self.0)
                .n
                .checked_sub(count)
                .expect("missing buffer suffix");
        }
    }

    /// The input must be independent of Lua stack slots. Growing a box
    /// can invoke Lua and move the stack.
    pub(super) fn append(&mut self, input: &[u8]) -> Lua<()> {
        self.add(input.as_ptr(), input.len(), false)
    }

    pub(super) fn replace(
        &mut self,
        mut text: &[u8],
        pattern: &[u8],
        replacement: &[u8],
    ) -> Lua<()> {
        if pattern.is_empty() {
            return Err(error(unsafe { &mut *(*self.0).L }, b"empty pattern"));
        }
        while let Some(start) = text.windows(pattern.len()).position(|w| w == pattern) {
            self.add(text.as_ptr(), start, false)?;
            self.add(replacement.as_ptr(), replacement.len(), false)?;
            text = &text[start + pattern.len()..];
        }
        self.add(text.as_ptr(), text.len(), false)
    }

    fn finish(&mut self) -> Lua<()> {
        let b = self.0;
        let (l, data, n) = unsafe { ((*b).L, (*b).b, (*b).n) };
        let s = unsafe { &mut *l };
        let slot = s.top_index() - 1;
        let inline = data == self.inline();
        if n > unsafe { (*b).size } {
            return Err(TOO_LARGE);
        }
        if inline {
            let bytes = unsafe { std::slice::from_raw_parts(data, n) };
            let value = s.api_string(bytes).ok_or_else(|| memory(s))?;
            s.push(value);
            s.luaC_checkGC();
        } else {
            let p = box_at(s, slot).ok_or_else(|| error(s, b"invalid buffer slot"))?;
            let dst = unsafe { (*p).resize(s, n + 1) }?;
            // Detach exactly once. The shared API retries the header with
            // the same live payload and releases it on terminal failure.
            let (owner, ud) = (s.allocator().f, s.allocator().ud);
            unsafe {
                dst.add(n).write(0);
                p.write(UBox::EMPTY);
                if rs_pushexternalstring_impl(l, dst.cast(), n, Some(owner), ud).is_null() {
                    return Err(LUA_ERRMEM); // the API already pushed the error
                }
                luaF_close(l, slot, crate::core::lfunc::CloseMode::KeepTop)?;
                (*l).put(slot, TValue::NIL);
                lua_State::gc_control(l, GcRequest::Step(n));
            }
        }
        let s = unsafe { &mut *l };
        s.put(slot, s.slot(s.top_index() - 1));
        s.pop_slots(1);
        Ok(())
    }
}

#[cfg(feature = "c-api")]
#[unsafe(no_mangle)]
unsafe extern "C" fn luaL_buffinit(l: *mut lua_State, b: *mut luaL_Buffer) {
    unsafe { luaL_buffinit_impl(l, b) }
}

unsafe fn luaL_buffinit_impl(l: *mut lua_State, b: *mut luaL_Buffer) {
    unsafe {
        (*b).b = Buffer(b).inline();
        (*b).size = LUAL_BUFFERSIZE;
        (*b).n = 0;
        (*b).L = l;
        (*l).push(TValue {
            tt: LUA_TLIGHTUSERDATA,
            value: Value { p: b.cast() },
        });
    }
}

#[cfg(feature = "c-api")]
#[unsafe(no_mangle)]
unsafe extern "C" fn rs_buffer_prepare(
    b: *mut luaL_Buffer,
    n: usize,
    out: *mut *mut c_char,
) -> c_int {
    match Buffer(b).prepare(n, false) {
        Ok(p) => {
            unsafe { out.write(p.cast()) };
            LUA_OK
        }
        Err(rc) => rc,
    }
}

#[cfg(feature = "c-api")]
#[unsafe(no_mangle)]
unsafe extern "C" fn rs_buffer_add(
    b: *mut luaL_Buffer,
    p: *const c_char,
    n: usize,
    value: bool,
) -> c_int {
    Buffer(b).add(p.cast(), n, value).err().unwrap_or(LUA_OK)
}

#[cfg(feature = "c-api")]
#[unsafe(no_mangle)]
unsafe extern "C" fn rs_buffer_replace(
    b: *mut luaL_Buffer,
    s: *const c_char,
    p: *const c_char,
    r: *const c_char,
) -> c_int {
    let (text, pattern, replacement) =
        unsafe { (CStr::from_ptr(s), CStr::from_ptr(p), CStr::from_ptr(r)) };
    Buffer(b)
        .replace(text.to_bytes(), pattern.to_bytes(), replacement.to_bytes())
        .err()
        .unwrap_or(LUA_OK)
}

#[cfg(feature = "c-api")]
#[unsafe(no_mangle)]
unsafe extern "C" fn rs_buffer_finish(b: *mut luaL_Buffer) -> c_int {
    Buffer(b).finish().err().unwrap_or(LUA_OK)
}

#[cfg(feature = "c-api")]
use std::ffi::{CStr, c_char};
