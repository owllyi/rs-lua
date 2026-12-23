//! Registry references, module loading and library registration. A loader
//! or a field metamethod can relocate the stack and raise a Lua error.
use crate::{
    core::{
        ldo::luaD_call,
        lstate::lua_State,
        ltm::{luaV_get, luaV_set_mode},
        lvm::runtime::{error, memory},
    },
    defs::lobject::TValue,
    ffi::lua::*,
};
use std::ffi::{CStr, c_char, c_int};

#[cfg(feature = "c-api")]
const LUA_REFNIL: c_int = -1;
const LUA_RIDX_GLOBALS: i64 = 2;
const LUA_LOADED_TABLE: &[u8] = b"_LOADED";

type Lua<T> = Result<T, c_int>;

#[repr(C)]
#[cfg(feature = "c-api")]
struct luaL_Reg {
    name: *const c_char,
    func: Option<lua_CFunction>,
}

/// Lua 5.5 stores the free-list head at t[1], leaving t[0] alone. All
/// reads and writes in this protocol deliberately bypass metamethods.
#[cfg(feature = "c-api")]
pub(super) fn reference(s: &mut lua_State, index: c_int) -> Lua<c_int> {
    let value = s.slot(s.top - 1);
    if value.tt == LUA_TNIL {
        s.top -= 1;
        return Ok(LUA_REFNIL);
    }
    let t = s
        .value(index)
        .and_then(TValue::table)
        .ok_or_else(|| error(s, b"table expected"))?;
    // The target and the value being referenced are still on the
    // stack (or in a pseudo-index). Do not carry a table borrow across
    // a write that may grow the array and run emergency GC.
    let head = unsafe { (*t).luaH_getint(1) };
    let free = if head.tt & 15 == LUA_TNUMBER {
        head.to_integer().unwrap_or(0) as c_int
    } else {
        api_raw_put(s, t, TValue::integer(1), TValue::integer(0))?;
        0
    };
    let id = if free != 0 {
        let next = unsafe { (*t).luaH_getint(i64::from(free)) };
        api_raw_put(s, t, TValue::integer(1), next)?;
        free
    } else {
        (unsafe { (*t).luaH_getn(s.seed) } as c_int).wrapping_add(1)
    };
    api_raw_put(s, t, TValue::integer(i64::from(id)), value)?;
    s.top -= 1;
    Ok(id)
}

#[cfg(feature = "c-api")]
fn unreference(s: &mut lua_State, index: c_int, id: c_int) -> Lua<()> {
    if id < 0 {
        return Ok(());
    }
    let t = s
        .value(index)
        .and_then(TValue::table)
        .ok_or_else(|| error(s, b"table expected"))?;
    let head = unsafe { (*t).luaH_getint(1) };
    api_raw_put(s, t, TValue::integer(i64::from(id)), head)?;
    api_raw_put(s, t, TValue::integer(1), TValue::integer(i64::from(id)))
}

/// The wrapper retains only the state pointer across nested VM calls.
/// Any values needed after a callback stay rooted in the Lua stack.
struct Register(*mut lua_State);

impl Register {
    fn state(&mut self) -> &mut lua_State {
        // The C API passes a live, exclusive state for this invocation.
        unsafe { &mut *self.0 }
    }

    fn string(&mut self, bytes: &[u8]) -> Lua<TValue> {
        let s = self.state();
        s.api_string(bytes).ok_or_else(|| memory(s))
    }

    fn field(&mut self, obj: TValue, name: &[u8]) -> Lua<TValue> {
        let key = self.string(name)?;
        unsafe { luaV_get(self.0, obj, key) }
    }

    fn set_field(&mut self, obj: TValue, name: &[u8], value: TValue) -> Lua<()> {
        // A freshly created name or a weak globals entry may have no
        // other root while the field name is interned.
        let s = self.state();
        let top = s.top;
        s.push(obj);
        s.push(value);
        let key = s.api_string(name);
        s.top = top;
        let key = key.ok_or_else(|| memory(s))?;
        unsafe { luaV_set_mode::<true>(self.0, obj, key, value) }
    }

    fn new_table(&mut self, fields: usize) -> Lua<TValue> {
        let s = self.state();
        // Keep room for an error while the newly allocated table is rooted.
        if !s.reserve(2) {
            return Err(memory(s));
        }
        let table = s.create_table::<true>(0, fields).ok_or_else(|| memory(s))?;
        s.push(table);
        s.luaC_checkGC();
        Ok(table)
    }

    fn subtable(&mut self, index: c_int, name: &[u8]) -> Lua<bool> {
        let s = self.state();
        let abs = s
            .index(index)
            .map_or(index, |at| (at - s.base + 1) as c_int);
        let obj = s.value(abs).unwrap_or(TValue::NIL);
        let old = self.field(obj, name)?;
        if old.table().is_some() {
            self.state().push(old);
            return Ok(true);
        }
        let new = self.new_table(0)?;
        // Re-read the destination after __index, including pseudo-indices.
        let obj = self.state().value(abs).unwrap_or(TValue::NIL);
        self.set_field(obj, name, new)?;
        Ok(false)
    }

    fn new_metatable(&mut self, name: &[u8]) -> Lua<bool> {
        let registry = self.state().registry;
        let old = self.field(registry, name)?;
        if old.tt != LUA_TNIL {
            self.state().push(old);
            return Ok(false);
        }
        let mt = self.new_table(2)?;
        let key = self.string(name)?;
        self.set_field(mt, b"__name", key)?;
        unsafe { luaV_set_mode::<true>(self.0, registry, key, mt) }?;
        Ok(true)
    }

    fn set_metatable(&mut self, name: &[u8]) -> Lua<()> {
        let registry = self.state().registry;
        let mt = self.field(registry, name)?;
        let s = self.state();
        if mt.tt != LUA_TNIL && mt.table().is_none() {
            return Err(error(s, b"invalid metatable"));
        }
        s.set_metatable(s.slot(s.top - 1), mt);
        Ok(())
    }

    #[cfg(feature = "c-api")]
    fn len(&mut self, index: c_int) -> Lua<lua_Integer> {
        let obj = self.state().value(index).unwrap_or(TValue::NIL);
        let len = unsafe { luaV_objlen(self.0, obj) }?;
        len.to_integer()
            .ok_or_else(|| error(self.state(), b"object length is not an integer"))
    }

    fn require(&mut self, name: &[u8], open: Option<lua_CFunction>, global: bool) -> Lua<()> {
        self.subtable(LUA_REGISTRYINDEX, LUA_LOADED_TABLE)?;
        let s = self.state();
        let at = s.top - 1;
        let loaded = s.slot(at);
        let cached = self.field(loaded, name)?;
        if cached.truth() {
            self.state().put(at, cached);
        } else {
            let s = self.state();
            if !s.reserve(3) {
                return Err(memory(s));
            }
            let loader = match open {
                Some(f) => s.luaF_newCclosure(f, 0).ok_or_else(|| memory(s))?,
                None => TValue::NIL,
            };
            s.push(loader);
            let arg = self.string(name)?;
            self.state().push(arg);
            self.state().luaC_checkGC();
            // Request exactly one result. Preserve the VM's original error
            // status and object for the enclosing protected C call.
            let rc = unsafe { luaD_call(self.0, 1, 1) };
            if rc != LUA_OK {
                return Err(rc);
            }
            let module = self.state().slot(at + 1);
            self.set_field(loaded, name, module)?;
            let s = self.state();
            s.put(at, module);
            s.top = at + 1;
        }
        if global {
            let s = self.state();
            let globals = unsafe { (*s.registry.table().unwrap()).luaH_getint(LUA_RIDX_GLOBALS) };
            let module = s.slot(at);
            self.set_field(globals, name, module)?;
        }
        Ok(())
    }

    #[cfg(feature = "c-api")]
    unsafe fn set_funcs(&mut self, mut list: *const luaL_Reg, nup: c_int) -> Lua<()> {
        let s = self.state();
        let n = u8::try_from(nup).map_err(|_| error(s, b"too many upvalues"))?;
        let top = s.top;
        if top - s.base <= usize::from(n) || !s.reserve(usize::from(n).max(2)) {
            return Err(error(s, b"stack overflow (too many upvalues)"));
        }
        let first = top - usize::from(n);
        // Each closure gets its own copy. The original upvalue slots stay
        // live during __newindex and any collection it may trigger.
        while !unsafe { (*list).name }.is_null() {
            let name = unsafe { CStr::from_ptr((*list).name) }.to_bytes();
            let s = self.state();
            let function = unsafe { (*list).func };
            let value = if let Some(f) = function {
                for i in first..top {
                    s.push(s.slot(i));
                }
                let Some(closure) = s.try_alloc(|s| s.luaF_newCclosure(f, n)) else {
                    s.top = top;
                    return Err(memory(s));
                };
                closure
            } else {
                TValue::boolean(false)
            };
            s.push(value);
            // A placeholder and a light C function do not allocate a closure.
            if n != 0 && function.is_some() {
                s.luaC_checkGC();
            }
            let target = s.slot(first - 1);
            self.set_field(target, name, value)?;
            self.state().top = top;
            list = unsafe { list.add(1) };
        }
        if first <= self.state().tbclist() {
            unsafe { luaF_close(self.0, first, crate::core::lfunc::CloseMode::KeepTop) }?;
        }
        self.state().set_top(first);
        Ok(())
    }
}

// C receives status separately from scalar results. A failed operation
// leaves the error object on the Lua stack, untouched by these adapters.
unsafe fn output<T>(result: Lua<T>, out: *mut T) -> c_int {
    match result {
        Ok(v) => {
            unsafe { out.write(v) };
            LUA_OK
        }
        Err(status) => status,
    }
}

#[cfg(feature = "c-api")]
#[unsafe(no_mangle)]
unsafe extern "C" fn rs_luaL_ref(l: *mut lua_State, t: c_int, out: *mut c_int) -> c_int {
    let l = crate::core::active::resolve(l);
    unsafe { output(reference(&mut *l, t), out) }
}

#[cfg(feature = "c-api")]
#[unsafe(no_mangle)]
unsafe extern "C" fn rs_luaL_unref(l: *mut lua_State, t: c_int, id: c_int) -> c_int {
    let l = crate::core::active::resolve(l);
    unreference(unsafe { &mut *l }, t, id)
        .err()
        .unwrap_or(LUA_OK)
}

#[cfg(feature = "c-api")]
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn rs_luaL_getsubtable(
    l: *mut lua_State,
    index: c_int,
    name: *const c_char,
    out: *mut c_int,
) -> c_int {
    let l = crate::core::active::resolve(l);
    unsafe { rs_luaL_getsubtable_impl(l, index, name, out) }
}

pub(super) unsafe fn rs_luaL_getsubtable_impl(
    l: *mut lua_State,
    index: c_int,
    name: *const c_char,
    out: *mut c_int,
) -> c_int {
    let name = unsafe { CStr::from_ptr(name) }.to_bytes();
    unsafe { output(Register(l).subtable(index, name).map(c_int::from), out) }
}

#[cfg(feature = "c-api")]
#[unsafe(no_mangle)]
unsafe extern "C" fn rs_luaL_requiref(
    l: *mut lua_State,
    name: *const c_char,
    open: Option<lua_CFunction>,
    glb: c_int,
) -> c_int {
    let l = crate::core::active::resolve(l);
    let name = unsafe { CStr::from_ptr(name) }.to_bytes();
    Register(l)
        .require(name, open, glb != 0)
        .err()
        .unwrap_or(LUA_OK)
}

#[cfg(feature = "c-api")]
#[unsafe(no_mangle)]
unsafe extern "C" fn rs_luaL_setfuncs(
    l: *mut lua_State,
    list: *const luaL_Reg,
    nup: c_int,
) -> c_int {
    let l = crate::core::active::resolve(l);
    unsafe { Register(l).set_funcs(list, nup) }
        .err()
        .unwrap_or(LUA_OK)
}

#[cfg(feature = "c-api")]
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn rs_luaL_newmetatable(
    l: *mut lua_State,
    name: *const c_char,
    out: *mut c_int,
) -> c_int {
    let l = crate::core::active::resolve(l);
    unsafe { rs_luaL_newmetatable_impl(l, name, out) }
}

pub(crate) unsafe fn rs_luaL_newmetatable_impl(
    l: *mut lua_State,
    name: *const c_char,
    out: *mut c_int,
) -> c_int {
    let name = unsafe { CStr::from_ptr(name) }.to_bytes();
    unsafe { output(Register(l).new_metatable(name).map(c_int::from), out) }
}

#[cfg(feature = "c-api")]
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn rs_luaL_setmetatable(
    l: *mut lua_State,
    name: *const c_char,
) -> c_int {
    let l = crate::core::active::resolve(l);
    unsafe { rs_luaL_setmetatable_impl(l, name) }
}

pub(crate) unsafe fn rs_luaL_setmetatable_impl(l: *mut lua_State, name: *const c_char) -> c_int {
    let name = unsafe { CStr::from_ptr(name) }.to_bytes();
    Register(l).set_metatable(name).err().unwrap_or(LUA_OK)
}

#[cfg(feature = "c-api")]
#[unsafe(no_mangle)]
unsafe extern "C" fn rs_luaL_len(l: *mut lua_State, index: c_int, out: *mut lua_Integer) -> c_int {
    let l = crate::core::active::resolve(l);
    unsafe { output(Register(l).len(index), out) }
}

#[cfg(not(feature = "c-api"))]
use super::{
    lbaselib::rs_base_open as luaopen_base, lcorolib::rs_co_open as luaopen_coroutine,
    ldblib::rs_db_open as luaopen_debug, liolib::rs_io_module as luaopen_io,
    lmathlib::rs_math_open as luaopen_math, loadlib::rs_luaopen_package as luaopen_package,
    loslib::rs_os_open as luaopen_os, lstrlib::rs_string_open as luaopen_string,
    ltablib::rs_luaopen_table as luaopen_table, lutf8lib::rs_luaopen_utf8 as luaopen_utf8,
};
#[cfg(feature = "c-api")]
// Bind the C boundaries, so an error can never jump through a Rust frame.
#[allow(improper_ctypes, reason = "C treats lua_State as an opaque pointer")]
unsafe extern "C" {
    fn luaopen_coroutine(l: *mut lua_State) -> c_int;
    fn luaopen_debug(l: *mut lua_State) -> c_int;
    fn luaopen_base(l: *mut lua_State) -> c_int;
    fn luaopen_string(l: *mut lua_State) -> c_int;
    fn luaopen_package(l: *mut lua_State) -> c_int;
    fn luaopen_io(l: *mut lua_State) -> c_int;
    fn luaopen_os(l: *mut lua_State) -> c_int;
    fn luaopen_math(l: *mut lua_State) -> c_int;
    fn luaopen_table(l: *mut lua_State) -> c_int;
    fn luaopen_utf8(l: *mut lua_State) -> c_int;
}

// Indices match the bit positions in lualib.h. Keep each unavailable
// library's slot reserved until its own entry point is ready.
const STANDARD_LIBS: [(&[u8], Option<lua_CFunction>); 10] = [
    (b"_G", Some(luaopen_base)),
    (b"package", Some(luaopen_package)),
    (b"coroutine", Some(luaopen_coroutine)),
    (b"debug", Some(luaopen_debug)),
    (b"io", Some(luaopen_io)),
    (b"math", Some(luaopen_math)),
    (b"os", Some(luaopen_os)),
    (b"string", Some(luaopen_string)),
    (b"table", Some(luaopen_table)),
    (b"utf8", Some(luaopen_utf8)),
];

impl Register {
    fn selected(&mut self, load: c_int, preload: c_int) -> Lua<()> {
        self.subtable(LUA_REGISTRYINDEX, b"_PRELOAD")?;
        let s = self.state();
        let preloaded = s.slot(s.top - 1);
        for (bit, (name, open)) in STANDARD_LIBS.into_iter().enumerate() {
            let Some(open) = open else { continue };
            let mask = 1 << bit;
            if load & mask != 0 {
                self.require(name, Some(open), true)?;
                self.state().top -= 1;
            } else if preload & mask != 0 {
                let s = self.state();
                let loader = s.luaF_newCclosure(open, 0).ok_or_else(|| memory(s))?;
                self.set_field(preloaded, name, loader)?;
            }
        }
        self.state().top -= 1;
        Ok(())
    }
}

#[cfg(feature = "c-api")]
#[unsafe(no_mangle)]
unsafe extern "C" fn rs_luaL_openselectedlibs(
    l: *mut lua_State,
    load: c_int,
    preload: c_int,
) -> c_int {
    let l = crate::core::active::resolve(l);
    unsafe { open_libraries(l, load, preload) }
}

pub(crate) unsafe fn open_libraries(l: *mut lua_State, load: c_int, preload: c_int) -> c_int {
    Register(l).selected(load, preload).err().unwrap_or(LUA_OK)
}

#[cfg(feature = "c-api")]
use crate::core::{lapi::api_raw_put, lfunc::luaF_close, ltm::luaV_objlen};
