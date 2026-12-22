#![cfg_attr(
    not(feature = "c-api"),
    allow(unused_unsafe, reason = "C wrapper statics become Rust function items")
)]
//! Lua 5.5 package library. Searchers and loaders can run arbitrary Lua or
//! C code. Keep the original package in their upvalues and live results on
//! the Lua stack while nested calls run.
use super::{
    lbuffer::{Buffer as LuaBuffer, LUAL_BUFFERSIZE, with_buffer, with_buffer_or},
    lcheck::{Text, push_where, type_error},
    loadfile::luaL_loadfilex_impl,
    lregister::rs_luaL_getsubtable_impl,
};
use crate::core::string_view;
use crate::{
    core::{
        ldo::luaD_call,
        lmem::{Allocator, Vector},
        lstate::lua_State,
        ltm::{luaV_get, luaV_set, luaV_set_mode},
        lvm::runtime::{error, luaV_concat, memory},
    },
    defs::lobject::TValue,
    ffi::lua::*,
};
use std::{
    ffi::{CStr, OsStr, c_int},
    fs::File,
};

type Lua<T> = Result<T, c_int>;
const LUA_RIDX_GLOBALS: i64 = 2;
const PACKAGE: c_int = LUA_REGISTRYINDEX - 1; // first upvalue

// Default Unix paths and config from the bundled Lua 5.5 luaconf.h.
const PATH: &[u8] = b"/usr/local/share/lua/5.5/?.lua;/usr/local/share/lua/5.5/?/init.lua;\
    /usr/local/lib/lua/5.5/?.lua;/usr/local/lib/lua/5.5/?/init.lua;./?.lua;./?/init.lua";
#[cfg(all(feature = "c-api", windows))]
const CPATH: &[u8] = b"./?.dll;./loadall.dll";
#[cfg(all(feature = "c-api", not(windows)))]
const CPATH: &[u8] = b"/usr/local/lib/lua/5.5/?.so;/usr/local/lib/lua/5.5/loadall.so;./?.so";
const CONFIG: &[u8] = b"/\n;\n?\n!\n-\n";

/// Temporary paths and formatted errors use the host allocator.
type Buffer = Scratch<128>;
type PathBuffer = Scratch<LUAL_BUFFERSIZE>;

struct Scratch<const N: usize> {
    alloc: Allocator,
    inline: [u8; N],
    data: Vector<u8>,
    len: usize,
}

impl<const N: usize> Scratch<N> {
    fn new(alloc: Allocator) -> Self {
        Self {
            alloc,
            inline: [0; N],
            data: Vector::default(),
            len: 0,
        }
    }

    fn bytes(&self) -> &[u8] {
        if self.len <= self.inline.len() {
            &self.inline[..self.len]
        } else {
            &self.data[..self.len]
        }
    }

    fn append(&mut self, part: &[u8]) -> Option<()> {
        let end = self.len.checked_add(part.len())?;
        if end <= self.inline.len() {
            self.inline[self.len..end].copy_from_slice(part);
            self.len = end;
            return Some(());
        }
        if end > self.data.len() {
            let cap = end.max(64).max(self.data.len().saturating_mul(2));
            let mut next = Vector::allocate(self.alloc, cap, 0)?;
            next[..self.len].copy_from_slice(self.bytes());
            self.data.release(self.alloc);
            self.data = next;
        }
        self.data[self.len..end].copy_from_slice(part);
        self.len = end;
        Some(())
    }

    fn parts(&mut self, parts: &[&[u8]]) -> Option<()> {
        for bytes in parts {
            self.append(bytes)?;
        }
        Some(())
    }

    fn replace(&mut self, mut src: &[u8], token: &[u8], with: &[u8]) -> Option<()> {
        if !token.is_empty() {
            while let Some(i) = src.windows(token.len()).position(|w| w == token) {
                self.append(&src[..i])?;
                self.append(with)?;
                src = &src[i + token.len()..];
            }
        }
        self.append(src)
    }
}

impl<const N: usize> Drop for Scratch<N> {
    fn drop(&mut self) {
        self.data.release(self.alloc);
    }
}

// The C package API treats names, separators and paths as NUL-terminated.
// Callers keep the corresponding string rooted while this slice is in use.
fn cstring(value: &TValue) -> &CStr {
    let p = value.string().unwrap();
    unsafe { CStr::from_ptr(string_view(p).as_ptr().cast()) }
}

fn text(value: &TValue) -> &[u8] {
    cstring(value).to_bytes()
}

#[cfg(feature = "c-api")]
#[cfg_attr(target_os = "linux", link(name = "dl"))]
unsafe extern "C" {
    #[cfg_attr(windows, link_name = "rs_win_open")]
    fn dlopen(path: *const c_char, flags: c_int) -> *mut c_void;
    #[cfg_attr(windows, link_name = "rs_win_sym")]
    fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
    #[cfg_attr(windows, link_name = "rs_win_error")]
    fn dlerror() -> *mut c_char;
    #[cfg_attr(windows, link_name = "rs_win_close")]
    fn dlclose(handle: *mut c_void) -> c_int;
    static rs_package_dlopen_flags: [c_int; 2];
}

// Each successful dlopen owns one loader reference, even if two paths
// resolve to the same handle. The records are shared by a state's threads.
#[cfg(feature = "c-api")]
struct Library {
    next: *mut Library,
    handle: *mut c_void,
    retired: bool,
}

#[cfg(feature = "c-api")]
#[derive(Default)]
pub(crate) struct Libraries(*mut Library);

#[cfg(feature = "c-api")]
impl Libraries {
    fn active(&self, handle: *mut c_void) -> bool {
        let mut p = self.0;
        while !p.is_null() {
            let lib = unsafe { &*p };
            if lib.handle == handle && !lib.retired {
                return true;
            }
            p = lib.next;
        }
        false
    }

    // Called only after all GC objects, including all external strings,
    // have been released. Unload in reverse order of successful opens.
    pub(crate) fn close(&mut self, alloc: Allocator) {
        while !self.0.is_null() {
            unsafe {
                let p = self.0;
                self.0 = (*p).next;
                debug_assert!((*p).retired);
                dlclose((*p).handle);
                alloc.resize(p, 1, 0);
            }
        }
    }
}

// As in Lua 5.5, the owner of a registry-held external string retires a
// library. The collector can reorder survivors, so unloading it here could
// invalidate another string's deallocator. Only touch this stable record:
// the collector already holds the heap borrow and no allocation is needed.
#[cfg(feature = "c-api")]
unsafe extern "C" fn retire(ud: *mut c_void, _: *mut c_void, _: usize, _: usize) -> *mut c_void {
    unsafe { (*ud.cast::<Library>()).retired = true };
    null_mut()
}

#[cfg(feature = "c-api")]
enum Lookup {
    Found(TValue),
    OpenError(TValue),
    SymbolError(TValue),
}

// Only plain, interned, NUL-free names have identical Lua and C keys.
// The caller roots the argument for the duration of this comparison.
#[inline]
fn plain_name(name: TValue) -> bool {
    name.tt == (LUA_VSHRSTR | 64)
        && !unsafe { string_view(name.string().unwrap()).as_bytes() }.contains(&0)
}

#[inline]
pub(crate) fn is_require(f: lua_CFunction) -> bool {
    // SAFETY: the shim exports this immutable function pointer at link time.
    std::ptr::fn_addr_eq(f, unsafe { rs_package_fn_require } as lua_CFunction)
}

/// The registry can be modified or resized by any Lua or C code.
/// The slot is usable only while a live node still has the expected key.
#[inline]
fn loaded_table(s: &mut lua_State) -> Option<TValue> {
    const KEY: &[u8] = b"_LOADED";
    let registry = s.registry.table()?;
    // SAFETY: the registry roots the live key and value during this lookup.
    if let Some((k, v)) = unsafe { (*registry).luaH_hint(s.heap.loaded_slot as usize) }
        && let Some(key) = k.string()
        && unsafe { string_view(key).as_bytes() == KEY }
    {
        return Some(v);
    }
    let key = s.cached_string(KEY)?;
    let (slot, value) = unsafe { (*registry).luaH_record(key) };
    s.heap.loaded_slot = slot as u32;
    (value.tt != LUA_TNIL).then_some(value)
}

/// A truthy raw hit cannot invoke __index or a loader. Re-read both tables
/// on every call. A miss, a non-table or a due GC step needs normal dispatch.
#[inline]
pub(crate) fn cached_require(s: &mut lua_State, func: usize) -> Option<TValue> {
    if s.top <= func + 1 || s.gc_due() {
        return None;
    }
    let name = s.slot(func + 1);
    if !plain_name(name) {
        return None;
    }
    let loaded = loaded_table(s)?.table()?;
    // SAFETY: the registry roots this table. No operation above can
    // allocate, collect or re-enter Lua. The name is a short string.
    let cached = unsafe { (*loaded).luaH_getshort(name) };
    cached.truth().then_some(cached)
}

struct Package(*mut lua_State);

impl Package {
    fn state(&mut self) -> &mut lua_State {
        // Only the guarded C entry points below construct a Package.
        unsafe { &mut *self.0 }
    }

    fn arg(&self, index: c_int) -> TValue {
        unsafe { (*self.0).value(index) }.unwrap_or(TValue::NIL)
    }

    fn string(&mut self, bytes: &[u8]) -> Lua<TValue> {
        let s = self.state();
        s.api_string(bytes).ok_or_else(|| memory(s))
    }

    fn push_parts(&mut self, parts: &[&[u8]]) -> Lua<()> {
        let s = self.state();
        // The caller keeps module and file names in argument/result slots.
        let msg = s
            .try_alloc(|s| {
                let mut msg = Buffer::new(s.alloc);
                msg.parts(parts)?;
                Some(msg)
            })
            .ok_or_else(|| memory(s))?;
        let value = s.api_string(msg.bytes()).ok_or_else(|| memory(s))?;
        s.push(value);
        Ok(())
    }

    // luaL_error adds the immediate caller's location only when raising
    // an error. Searchers returning diagnostic strings must leave them bare.
    #[cold]
    fn fail(&mut self, parts: &[&[u8]]) -> c_int {
        let s = self.state();
        let mut msg = Buffer::new(s.alloc);
        if let Some((name, line)) = s.caller_location(1) {
            let n = name.iter().position(|&b| b == 0).unwrap_or(name.len());
            if msg
                .parts(&[&name[..n], format!(":{line}: ").as_bytes()])
                .is_none()
            {
                return memory(s);
            }
        }
        if msg.parts(parts).is_none() {
            return memory(s);
        }
        error(s, msg.bytes())
    }

    fn field(&mut self, obj: TValue, key: &[u8]) -> Lua<TValue> {
        let key = self.string(key)?;
        unsafe { luaV_get(self.0, obj, key) }
    }

    fn set(&mut self, obj: TValue, key: &[u8], value: TValue) -> Lua<()> {
        let s = self.state();
        // Keep newly constructed path/config strings live across key allocation.
        s.push(value);
        let key = s.api_string(key);
        s.top -= 1;
        let key = key.ok_or_else(|| memory(s))?;
        unsafe { luaV_set_mode::<true>(self.0, obj, key, value) }
    }

    fn subtable(&mut self, name: &CStr) -> Lua<TValue> {
        let mut found = 0;
        // This internal Rust entry returns status before its public C
        // wrapper could raise, and leaves the table rooted at the top.
        let rc = unsafe {
            rs_luaL_getsubtable_impl(self.0, LUA_REGISTRYINDEX, name.as_ptr(), &mut found)
        };
        if rc != LUA_OK {
            return Err(rc);
        }
        Ok(self.arg(-1))
    }

    fn call(&mut self, args: c_int, results: c_int) -> Lua<()> {
        let status = unsafe { luaD_call(self.0, args, results) };
        if status == LUA_OK {
            Ok(())
        } else {
            Err(status)
        }
    }

    fn as_string(&mut self, index: c_int) -> Lua<Option<TValue>> {
        let value = self.arg(index);
        if value.string().is_some() {
            return Ok(Some(value));
        }
        let mut buf = [0; 64];
        let Some(n) = value.luaO_tostringbuff(&mut buf) else {
            return Ok(None);
        };
        let s = self.state();
        let v = s.api_string(&buf[..n]).ok_or_else(|| memory(s))?;
        s.put(s.index(index).unwrap(), v);
        Ok(Some(v))
    }

    fn checked_string(&mut self, index: c_int) -> Lua<TValue> {
        self.as_string(index)?
            .ok_or_else(|| unsafe { type_error(self.0, index, b"string") })
    }

    fn optional_string(&mut self, index: c_int) -> Lua<Option<TValue>> {
        if self.arg(index).tt == LUA_TNIL {
            Ok(None)
        } else {
            self.checked_string(index).map(Some)
        }
    }

    fn set_path(&mut self, package: TValue, key: &[u8], env: &str, default: &[u8]) -> Lua<()> {
        let path = std::env::var_os(format!("{env}_5_5")).or_else(|| std::env::var_os(env));
        let registry = self.state().registry;
        let value = if let Some(path) = path
            && !self.field(registry, b"LUA_NOENV")?.truth()
        {
            let src = path.as_encoded_bytes();
            // Only the first double separator is expanded. Do not add a
            // separator on a side where there was no prefix or suffix.
            if let Some(i) = src.windows(2).position(|w| w == b";;") {
                let before = if i == 0 { &[][..] } else { &src[..=i] };
                let after = if i + 2 == src.len() {
                    &[][..]
                } else {
                    &src[i + 1..]
                };
                let path = self
                    .state()
                    .try_alloc(|s| {
                        let mut path = Buffer::new(s.alloc);
                        path.parts(&[before, default, after])?;
                        Some(path)
                    })
                    .ok_or_else(|| memory(self.state()))?;
                self.string(path.bytes())?
            } else {
                self.string(src)?
            }
        } else {
            self.string(default)?
        };
        self.set(package, key, value)
    }

    /// Expand before splitting, so all '?' markers and separators inside
    /// the substituted module name follow Lua's searchpath rules.
    #[inline(never)]
    fn find(&mut self, name: &[u8], path: &[u8], sep: &[u8], dir: &[u8]) -> Lua<(bool, TValue)> {
        let l = self.0;
        let s = self.state();
        // Construct private bytes before a buffer box can run finalizers.
        // Only private allocation is retried, never a filesystem probe.
        let converted = !sep.is_empty() && name.contains(&sep[0]);
        let module;
        let name = if converted {
            module = s
                .try_alloc(|s| {
                    let mut expanded = PathBuffer::new(s.alloc);
                    expanded.replace(name, sep, dir)?;
                    Some(expanded)
                })
                .ok_or_else(|| memory(s))?;
            let value = s.api_string(module.bytes()).ok_or_else(|| memory(s))?;
            s.push(value);
            module.bytes()
        } else {
            name
        };
        let names = s
            .try_alloc(|s| {
                let mut names = PathBuffer::new(s.alloc);
                names.replace(path, b"?", name)?;
                Some(names)
            })
            .ok_or_else(|| memory(s))?;
        // SAFETY: both buffers operate in the active package frame. Only
        // the owned candidate bytes and the raw state cross box allocation.
        let found = unsafe {
            with_buffer_or(l, |buffer| {
                buffer.append(names.bytes())?;
                buffer.append(b"\0")?;
                for candidate in names.bytes().split(|&b| b == b';') {
                    #[cfg(unix)]
                    let file = <OsStr as std::os::unix::ffi::OsStrExt>::from_bytes(candidate);
                    #[cfg(windows)]
                    let file = OsStr::new(std::str::from_utf8(candidate).unwrap_or(""));
                    if !candidate.is_empty() && File::open(file).is_ok() {
                        return self.string(candidate).map(Some);
                    }
                }
                Ok(None)
            })
        }?;
        if let Some(file) = found {
            return Ok((true, file));
        }
        // The expanded pathname (including its terminator) stays visible
        // underneath the error results, as it does in Lua's searchpath.
        unsafe {
            with_buffer(l, |message| {
                message.append(b"no file '")?;
                message.replace(names.bytes(), b";", b"'\n\tno file '")?;
                message.append(b"'")
            })
        }?;
        let s = self.state();
        s.top -= 1;
        Ok((false, s.slot(s.top)))
    }

    fn searchpath(&mut self) -> Lua<c_int> {
        let name = self.checked_string(1)?;
        let path = self.checked_string(2)?;
        let sep = self.optional_string(3)?;
        let dir = self.optional_string(4)?;
        let (found, result) = self.find(
            text(&name),
            text(&path),
            sep.as_ref().map_or(&b"."[..], text),
            dir.as_ref().map_or(&b"/"[..], text),
        )?;
        let s = self.state();
        if !found {
            s.push(TValue::NIL);
        }
        s.push(result);
        Ok(if found { 1 } else { 2 })
    }

    fn preload(&mut self) -> Lua<c_int> {
        self.checked_string(1)?;
        let registry = self.state().registry;
        let preload = self.field(registry, b"_PRELOAD")?;
        self.state().push(preload);
        let arg = self.checked_string(1)?;
        let loader = self.field(preload, text(&arg))?;
        self.state().push(loader);
        if loader.tt == LUA_TNIL {
            let arg = self.checked_string(1)?;
            self.push_parts(&[b"no field package.preload['", text(&arg), b"']"])?;
            return Ok(1);
        }
        let s = self.state();
        let source = s.api_string(b":preload:").ok_or_else(|| memory(s))?;
        self.state().push(source);
        Ok(2)
    }

    fn find_file(&mut self, index: c_int, key: &[u8]) -> Lua<(bool, TValue)> {
        let path = self.field(self.arg(PACKAGE), key)?;
        self.state().push(path);
        let Some(path) = self.as_string(-1)? else {
            return Err(self.fail(&[b"'package.", key, b"' must be a string"]));
        };
        // Looking up package.path/cpath may have invoked __index. Fetch
        // the rooted argument or C root prefix only after that call.
        let arg = self.checked_string(index)?;
        let (found, file) = self.find(text(&arg), text(&path), b".", b"/")?;
        self.state().push(file);
        Ok((found, file))
    }

    fn load_error(&mut self, name: &[u8], file: TValue, reason: TValue) -> Lua<c_int> {
        Err(self.fail(&[
            b"error loading module '",
            name,
            b"' from file '",
            text(&file),
            b"':\n\t",
            text(&reason),
        ]))
    }

    fn lua_searcher(&mut self) -> Lua<c_int> {
        self.checked_string(1)?;
        let (found, file) = self.find_file(1, b"path")?;
        if !found {
            return Ok(1);
        }
        let rc = unsafe { luaL_loadfilex_impl(self.0, cstring(&file).as_ptr(), c"bt".as_ptr()) };
        if rc == LUA_ERRMEM {
            return Err(rc);
        }
        if rc != LUA_OK {
            let arg = self.checked_string(1)?;
            return self.load_error(text(&arg), file, self.arg(-1));
        }
        self.state().push(file);
        Ok(2)
    }

    #[cfg(feature = "c-api")]
    fn loader_message(&mut self) -> Lua<TValue> {
        let msg = unsafe { dlerror() };
        if msg.is_null() {
            self.string(b"dynamic loader returned a null address")
        } else {
            self.string(unsafe { CStr::from_ptr(msg) }.to_bytes())
        }
    }

    // The _CLIBS table is rooted at the top. Install the owner before
    // publishing the light userdata, so a failed reference cannot leave a
    // cached handle without a lifetime guard.
    #[cfg(feature = "c-api")]
    fn keep_library(&mut self, clibs: TValue, path: &CStr, handle: *mut c_void) -> Lua<()> {
        let s = self.state();
        let record = unsafe { s.alloc.new_block::<Library>(0) };
        if record.is_null() {
            unsafe { dlclose(handle) };
            return Err(memory(s));
        }
        let dummy = c"01234567890";
        let guard = unsafe {
            record.write(Library {
                next: s.heap.libraries.0,
                handle,
                retired: false,
            });
            s.luaS_newextlstr(
                dummy.as_ptr().cast(),
                dummy.to_bytes().len(),
                Some(retire),
                record.cast(),
            )
        };
        let Some(guard) = guard else {
            // luaS_newextlstr has already called retire on allocation failure.
            unsafe {
                dlclose(handle);
                s.alloc.resize(record, 1, 0);
            }
            return Err(memory(s));
        };
        s.heap.libraries.0 = record;
        s.push(guard);
        reference(s, -2)?;
        let cached = TValue {
            tt: LUA_TLIGHTUSERDATA,
            value: Value { p: handle },
        };
        self.set(clibs, path.to_bytes(), cached)
    }

    #[cfg(feature = "c-api")]
    fn lookup(&mut self, path: &CStr, symbol: &CStr) -> Lua<Lookup> {
        let global = symbol.to_bytes().first() == Some(&b'*');
        let registry = self.state().registry;
        let clibs = self.field(registry, b"_CLIBS")?;
        self.state().push(clibs);
        let cached = self.field(clibs, path.to_bytes())?;
        // A host can mutate the registry. Never pass an arbitrary light
        // userdata to dlsym in place of a handle owned by this state.
        let handle = if cached.tt == LUA_TLIGHTUSERDATA
            && let Some(p) = cached.user_pointer()
            && self.state().heap.libraries.active(p)
        {
            p
        } else {
            let p = unsafe { dlopen(path.as_ptr(), rs_package_dlopen_flags[usize::from(global)]) };
            if p.is_null() {
                self.state().top -= 1;
                return self.loader_message().map(Lookup::OpenError);
            }
            self.keep_library(clibs, path, p)?;
            p
        };
        self.state().top -= 1;
        if global {
            return Ok(Lookup::Found(TValue::boolean(true)));
        }
        let addr = unsafe { dlsym(handle, symbol.as_ptr()) };
        if addr.is_null() {
            return self.loader_message().map(Lookup::SymbolError);
        }
        // POSIX supports converting dlsym's result to a function pointer.
        // The VM invokes it only through the ordinary protected C boundary.
        let f = unsafe { std::mem::transmute::<*mut c_void, lua_CFunction>(addr) };
        Ok(Lookup::Found(TValue {
            tt: LUA_VLCF,
            value: Value { f },
        }))
    }

    #[cfg(feature = "c-api")]
    fn loadlib(&mut self) -> Lua<c_int> {
        let file = self.checked_string(1)?;
        let symbol = self.checked_string(2)?;
        let (msg, stage) = match self.lookup(cstring(&file), cstring(&symbol))? {
            Lookup::Found(v) => {
                self.state().push(v);
                return Ok(1);
            }
            Lookup::OpenError(msg) => (msg, b"open"),
            Lookup::SymbolError(msg) => (msg, b"init"),
        };
        let s = self.state();
        s.push(TValue::NIL);
        s.push(msg);
        let stage = self.string(stage)?;
        self.state().push(stage);
        Ok(3)
    }

    #[cfg(feature = "c-api")]
    fn open_symbol(&mut self, file: TValue, name: &[u8]) -> Lua<Lookup> {
        let mut symbol = Buffer::new(self.state().alloc);
        symbol
            .append(b"luaopen_")
            .and_then(|()| symbol.replace(name, b".", b"_"))
            .and_then(|()| symbol.append(b"\0"))
            .ok_or_else(|| memory(self.state()))?;
        // Module names are truncated at the first NUL before substitution.
        let symbol = CStr::from_bytes_with_nul(symbol.bytes()).unwrap();
        self.lookup(cstring(&file), symbol)
    }

    #[cfg(feature = "c-api")]
    fn loadfunc(&mut self, file: TValue, name: &[u8]) -> Lua<Lookup> {
        if let Some(i) = name.iter().position(|&b| b == b'-') {
            // First try the prefix; older modules used the suffix instead.
            match self.open_symbol(file, &name[..i])? {
                Lookup::SymbolError(_) => self.open_symbol(file, &name[i + 1..]),
                other => Ok(other),
            }
        } else {
            self.open_symbol(file, name)
        }
    }

    #[cfg(feature = "c-api")]
    fn native_searcher(&mut self, root: bool) -> Lua<c_int> {
        let arg = self.checked_string(1)?;
        let target = if root {
            let name = text(&arg);
            let Some(i) = name.iter().position(|&b| b == b'.') else {
                return Ok(0);
            };
            let prefix = self.string(&name[..i])?;
            self.state().push(prefix);
            -2 // the path will be on top when find_file reads the prefix
        } else {
            1
        };
        let (found, file) = self.find_file(target, b"cpath")?;
        if !found {
            return Ok(1);
        }
        // Buffer allocation in find_file can re-enter Lua. Reload the
        // argument from its rooted slot before borrowing the symbol name.
        let arg = self.checked_string(1)?;
        let name = text(&arg);
        match self.loadfunc(file, name)? {
            Lookup::Found(loader) => {
                let s = self.state();
                s.push(loader);
                s.push(file);
                Ok(2)
            }
            Lookup::SymbolError(_) if root => {
                self.push_parts(&[b"no module '", name, b"' in file '", text(&file), b"'"])?;
                Ok(1)
            }
            Lookup::OpenError(msg) | Lookup::SymbolError(msg) => self.load_error(name, file, msg),
        }
    }

    #[cfg(feature = "c-api")]
    fn c_searcher(&mut self) -> Lua<c_int> {
        self.native_searcher(false)
    }

    #[cfg(feature = "c-api")]
    fn croot_searcher(&mut self) -> Lua<c_int> {
        self.native_searcher(true)
    }

    // Use the already interned argument as a key when it has the same
    // bytes as its C string. External strings and names containing NUL
    // still follow the normal conversion and allocation path.
    #[inline]
    fn module_key(&mut self) -> Lua<TValue> {
        let name = self.arg(1);
        if plain_name(name) {
            return Ok(name);
        }
        let name = self.checked_string(1)?;
        self.string(text(&name))
    }

    fn find_loader(&mut self) -> Lua<()> {
        let searchers = self.field(self.arg(PACKAGE), b"searchers")?;
        if searchers.table().is_none() {
            return Err(self.fail(&[b"'package.searchers' must be a table"]));
        }
        self.state().push(searchers);
        // SAFETY: the require frame owns the buffer at slot 4. A miss
        // leaves it on top for pushresult. A hit keeps the placeholder
        // or to-be-closed box below the loader and its data.
        if unsafe { with_buffer_or(self.0, |buf| self.search_loaders(buf)) }?.is_some() {
            return Ok(());
        }
        // luaL_error pushes the location separately. Its nonthrowing
        // formatter leaves the stack unchanged on failure. In that case
        // Lua concatenates the existing detail with the location.
        let rc = push_where(self.state(), 1);
        if rc != LUA_OK {
            return Err(rc);
        }
        let name = self.checked_string(1)?;
        let detail = self.checked_string(-2)?;
        let s = self.state();
        let mut message = Text::new(s);
        for part in [
            b"module '".as_slice(),
            text(&name),
            b"' not found:",
            text(&detail),
        ] {
            message.add_format(s, part);
        }
        message.push(s);
        let at = s.top - 2;
        // SAFETY: detail and location remain rooted even on a failed push.
        unsafe { luaV_concat(self.0, at, 2) }?;
        Err(LUA_ERRRUN)
    }

    fn search_loaders(&mut self, messages: &mut LuaBuffer) -> Lua<Option<()>> {
        const PREFIX: &[u8] = b"\n\t";
        messages.append(PREFIX)?;
        let mut index = 1;
        loop {
            // A searcher may re-enter Lua and run the collector. Resolve
            // the table and the name from their live slots on each pass.
            let Some(t) = self.arg(3).table() else {
                return Err(self.fail(&[b"'package.searchers' must be a table"]));
            };
            let searcher = unsafe { (*t).luaH_getint(index) };
            if searcher.tt == LUA_TNIL {
                messages.remove_suffix(PREFIX.len());
                return Ok(None);
            }
            self.state().push(searcher);
            let query = self.module_key()?;
            self.state().push(query);
            self.state().luaC_checkGC();
            self.call(1, 2)?;
            let result = self.arg(-2);
            if result.tt & 15 == LUA_TFUNCTION {
                return Ok(Some(()));
            }
            self.state().top -= 1;
            if self.as_string(-1)?.is_some() {
                if result.tt & 15 == LUA_TNUMBER {
                    self.state().luaC_checkGC();
                }
                messages.append_slot(-1)?;
                self.state().top -= 1;
                messages.append(PREFIX)?;
            } else {
                self.state().top -= 1;
            }
            index += 1;
        }
    }

    fn require_module(&mut self) -> Lua<c_int> {
        self.checked_string(1)?;
        let s = self.state();
        s.set_top(s.base + 1);
        let loaded = if let Some(value) = loaded_table(s) {
            value
        } else {
            let registry = s.registry;
            self.field(registry, b"_LOADED")?
        };
        self.state().push(loaded);
        let key = self.module_key()?;
        let cached = unsafe { luaV_get(self.0, loaded, key) }?;
        if cached.truth() {
            self.state().push(cached);
            return Ok(1);
        }
        self.find_loader()?;
        // Keep the searcher's second result below the call frame. A loader
        // can collect, re-enter require or install its own cache entry.
        let name = self.arg(1);
        let s = self.state();
        let at = s.top - 2;
        let loader = s.slot(at);
        let data = s.slot(at + 1);
        s.put(at, data);
        s.put(at + 1, loader);
        s.push(name);
        s.push(data);
        self.call(2, 1)?;
        let value = self.arg(-1);
        if value.tt != LUA_TNIL {
            let key = self.module_key()?;
            unsafe { luaV_set_mode::<true>(self.0, self.arg(2), key, value) }?;
        }
        self.state().top -= 1;
        let key = self.module_key()?;
        let mut result = unsafe { luaV_get(self.0, self.arg(2), key) }?;
        if result.tt == LUA_TNIL {
            result = TValue::boolean(true);
            let key = self.module_key()?;
            unsafe { luaV_set_mode::<true>(self.0, self.arg(2), key, result) }?;
        }
        let s = self.state();
        let data = s.slot(at);
        s.put(at, result);
        s.push(data);
        Ok(2)
    }

    fn capture(&mut self, func: lua_CFunction, package: TValue) -> Lua<TValue> {
        let s = self.state();
        s.push(package);
        s.try_alloc(|s| s.luaF_newCclosure(func, 1))
            .ok_or_else(|| memory(s))
    }

    fn open(&mut self) -> Lua<c_int> {
        // luaopen_package can also be invoked directly by an embedding host.
        if !self.state().api_reserve(4) {
            return Err(memory(self.state()));
        }
        #[cfg(feature = "c-api")]
        {
            self.subtable(c"_CLIBS")?;
            self.state().top -= 1;
        }
        let s = self.state();
        let package = s.create_table::<true>(0, 8).ok_or_else(|| memory(s))?;
        s.push(package);
        let searchers = s.create_table::<true>(4, 0).ok_or_else(|| memory(s))?;
        s.push(searchers);
        #[cfg(feature = "c-api")]
        let funcs = unsafe {
            [
                rs_package_fn_preload,
                rs_package_fn_lua,
                rs_package_fn_c,
                rs_package_fn_croot,
            ]
        };
        #[cfg(not(feature = "c-api"))]
        let funcs: [lua_CFunction; 2] = [rs_package_fn_preload, rs_package_fn_lua];
        for (i, func) in funcs.into_iter().enumerate() {
            let closure = self.capture(func, package)?;
            unsafe { luaV_set(self.0, searchers, TValue::integer(i as i64 + 1), closure) }?;
        }
        self.set(package, b"searchers", searchers)?;
        self.state().top -= 1;
        #[cfg(feature = "c-api")]
        let funcs = unsafe {
            [
                (&b"loadlib"[..], rs_package_fn_loadlib),
                (&b"searchpath"[..], rs_package_fn_searchpath),
            ]
        };
        #[cfg(not(feature = "c-api"))]
        let funcs: [(&[u8], lua_CFunction); 1] = [(b"searchpath", rs_package_fn_searchpath)];
        for (name, f) in funcs {
            let s = self.state();
            let func = s.luaF_newCclosure(f, 0).ok_or_else(|| memory(s))?;
            self.set(package, name, func)?;
        }
        self.set_path(package, b"path", "LUA_PATH", PATH)?;
        #[cfg(feature = "c-api")]
        self.set_path(package, b"cpath", "LUA_CPATH", CPATH)?;
        let config = self.string(CONFIG)?;
        self.set(package, b"config", config)?;
        for field in [c"_LOADED", c"_PRELOAD"] {
            let table = self.subtable(field)?;
            let key = if field == c"_LOADED" {
                &b"loaded"[..]
            } else {
                &b"preload"[..]
            };
            self.set(package, key, table)?;
            self.state().top -= 1;
        }
        let s = self.state();
        let globals = unsafe { (*s.registry.table().unwrap()).luaH_getint(LUA_RIDX_GLOBALS) };
        let require = self.capture(unsafe { rs_package_fn_require } as lua_CFunction, package)?;
        self.state().push(require);
        self.set(globals, b"require", require)?;
        let s = self.state();
        s.top -= 1;
        Ok(1)
    }
}

#[cfg(feature = "c-api")]
unsafe extern "C" {
    static rs_package_fn_loadlib: lua_CFunction;
    static rs_package_fn_c: lua_CFunction;
    static rs_package_fn_croot: lua_CFunction;
    static rs_package_fn_searchpath: lua_CFunction;
    static rs_package_fn_preload: lua_CFunction;
    static rs_package_fn_lua: lua_CFunction;
    static rs_package_fn_require: lua_CFunction;
}

macro_rules! entry {
    ($symbol:ident, $method:ident) => {
        #[cfg_attr(feature = "c-api", unsafe(no_mangle))]
        pub(super) unsafe extern "C" fn $symbol(l: *mut lua_State) -> c_int {
            match Package(l).$method() {
                Ok(n) => {
                    // Also collect on direct calls to a searcher. The results
                    // remain on the stack until the C boundary returns.
                    unsafe { (*l).luaC_checkGC() };
                    n
                }
                Err(status) => -status,
            }
        }
    };
}

entry!(rs_luaopen_package, open);
#[cfg(feature = "c-api")]
entry!(rs_package_loadlib, loadlib);
entry!(rs_package_searchpath, searchpath);
entry!(rs_package_preload, preload);
entry!(rs_package_lua, lua_searcher);
#[cfg(feature = "c-api")]
entry!(rs_package_c, c_searcher);
#[cfg(feature = "c-api")]
entry!(rs_package_croot, croot_searcher);
entry!(rs_package_require, require_module);

#[cfg(not(feature = "c-api"))]
use rs_package_lua as rs_package_fn_lua;

#[cfg(not(feature = "c-api"))]
use rs_package_preload as rs_package_fn_preload;

#[cfg(not(feature = "c-api"))]
use rs_package_searchpath as rs_package_fn_searchpath;

#[cfg(not(feature = "c-api"))]
use rs_package_require as rs_package_fn_require;

#[cfg(feature = "c-api")]
use {
    super::lregister::reference,
    crate::defs::lobject::Value,
    std::{
        ffi::{c_char, c_void},
        ptr::null_mut,
    },
};
