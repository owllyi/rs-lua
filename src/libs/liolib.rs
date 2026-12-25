//! Standard I/O on the host's POSIX FILE streams. The public userdata
//! starts with luaL_Stream, so a C module can supply its own close callback.
use super::{
    lcheck::{arg_error, type_error},
    loslib::{clear_errno, errno, exec_result, file_result},
};
use crate::core::string_view;
use crate::{
    core::{
        lmem::Allocator,
        lobject::{decimal_point, luaO_str2num},
        lstate::lua_State,
        ltm::{luaV_get, luaV_set},
        lvm::runtime::{error, memory},
    },
    defs::lobject::TValue,
    ffi::{bridge::invoke_c, lua::*},
};
use std::{
    ffi::{CStr, c_char, c_int, c_void},
    ptr::{self, null, null_mut},
};

type Lua<T> = Result<T, c_int>;
type Results = Lua<c_int>;
type File = *mut c_void;
type Str = *const c_char;
const FILE_HANDLE: &CStr = c"FILE*";
const INPUT: &[u8] = b"_IO_input";
const OUTPUT: &[u8] = b"_IO_output";
const BLOCK: usize = 16 * size_of::<File>() * size_of::<lua_Number>();
const MAX_FORMATS: usize = 250;

#[repr(C)]
struct luaL_Stream {
    f: File,
    closef: Option<lua_CFunction>,
}

unsafe extern "C" {
    #[cfg_attr(target_os = "macos", link_name = "__stdinp")]
    #[cfg(not(windows))]
    static mut stdin: File;
    #[cfg_attr(target_os = "macos", link_name = "__stdoutp")]
    #[cfg(not(windows))]
    static mut stdout: File;
    #[cfg_attr(target_os = "macos", link_name = "__stderrp")]
    #[cfg(not(windows))]
    static mut stderr: File;
    #[cfg_attr(all(target_os = "linux", target_env = "gnu"), link_name = "fopen64")]
    fn fopen(path: Str, mode: Str) -> File;
    #[cfg_attr(all(target_os = "linux", target_env = "gnu"), link_name = "tmpfile64")]
    fn tmpfile() -> File;
    #[cfg_attr(windows, link_name = "_popen")]
    fn popen(command: Str, mode: Str) -> File;
    #[cfg_attr(windows, link_name = "_pclose")]
    fn pclose(file: File) -> c_int;
    fn fclose(file: File) -> c_int;
    fn fflush(file: File) -> c_int;
    fn setvbuf(file: File, buf: *mut c_char, mode: c_int, size: usize) -> c_int;
    #[cfg_attr(all(target_os = "linux", target_env = "gnu"), link_name = "fseeko64")]
    #[cfg_attr(windows, link_name = "_fseeki64")]
    fn fseeko(file: File, offset: i64, mode: c_int) -> c_int;
    #[cfg_attr(all(target_os = "linux", target_env = "gnu"), link_name = "ftello64")]
    #[cfg_attr(windows, link_name = "_ftelli64")]
    fn ftello(file: File) -> i64;
    fn clearerr(file: File);
    fn ferror(file: File) -> c_int;
    fn fread(p: *mut c_void, size: usize, count: usize, file: File) -> usize;
    fn fwrite(p: *const c_void, size: usize, count: usize, file: File) -> usize;
    #[cfg_attr(windows, link_name = "_lock_file")]
    fn flockfile(file: File);
    #[cfg_attr(windows, link_name = "_unlock_file")]
    fn funlockfile(file: File);
    fn getc(file: File) -> c_int;
    #[cfg_attr(windows, link_name = "_fgetc_nolock")]
    fn getc_unlocked(file: File) -> c_int;
    fn ungetc(ch: c_int, file: File) -> c_int;
    fn isspace(ch: c_int) -> c_int;
    fn strerror(code: c_int) -> Str;
    fn snprintf(p: *mut c_char, size: usize, fmt: Str, ...) -> c_int;
}

// The auxiliary-library entry points below return a status to the caller.
// Only their outer C wrappers, which are not used here, can jump.
use super::{
    lcheck::{
        rs_aux_checkoption_impl, rs_aux_checkstack_impl, rs_aux_integer_impl, rs_aux_string_impl,
    },
    lregister::{rs_luaL_newmetatable_impl, rs_luaL_setmetatable_impl},
};
use crate::core::luserdata::rs_aux_udata_impl;
fn check(status: c_int) -> Lua<()> {
    if status == LUA_OK {
        Ok(())
    } else {
        Err(status)
    }
}

macro_rules! callbacks {
    ($($entry:ident => $name:ident: $method:ident($($arg:expr),*)),+ $(,)?) => {
        #[cfg(not(feature = "c-api"))]
        pub(crate) use callbacks::{$($entry),+};
        #[cfg(feature = "c-api")]
        #[allow(improper_ctypes, reason = "C treats lua_State as an opaque pointer")]
        unsafe extern "C" {
            $(
                #[link_name = concat!("rs_wrap_io_", stringify!($name))]
                fn $entry(l: *mut lua_State) -> c_int;
            )+
        }
        mod callbacks {
            use super::*;
            $(
                #[cfg_attr(any(feature = "c-api",not(feature = "rust-api")),unsafe(export_name = concat!("rs_io_", stringify!($name))))]
                pub(crate) unsafe extern "C" fn $entry(l: *mut lua_State) -> c_int {
                    Io(l).$method($($arg),*).unwrap_or_else(|rc| -rc)
                }
            )+
        }
    }
}

callbacks!(
    IoClose => close: close(true), IoFlush => flush: flush(true),
    IoInput => input: default_stream(INPUT, c"r"), IoLines => lines: lines(true),
    IoOpen => open: open(false), IoOutput => output: default_stream(OUTPUT, c"w"),
    IoPopen => popen: open(true), IoRead => read: read(true),
    IoTmpfile => tmpfile: tmpfile(), IoType => type: file_type(),
    IoWrite => write: write(true), FileRead => f_read: read(false),
    FileWrite => f_write: write(false), FileLines => f_lines: lines(false),
    FileFlush => f_flush: flush(false), FileSeek => f_seek: seek(),
    FileClose => f_close: close(false), FileSetvbuf => f_setvbuf: setvbuf(),
    FileGc => f_gc: gc(), FileToString => f_tostring: tostring(),
    ReadLine => readline: iterate(), CloseFile => fclose: finish(false),
    ClosePipe => pclose: finish(true), NoClose => noclose: noclose(),
);

const LIBRARY: &[(&[u8], lua_CFunction)] = &[
    (b"close", IoClose),
    (b"flush", IoFlush),
    (b"input", IoInput),
    (b"lines", IoLines),
    (b"open", IoOpen),
    (b"output", IoOutput),
    (b"popen", IoPopen),
    (b"read", IoRead),
    (b"tmpfile", IoTmpfile),
    (b"type", IoType),
    (b"write", IoWrite),
];
const METHODS: &[(&[u8], lua_CFunction)] = &[
    (b"read", FileRead),
    (b"write", FileWrite),
    (b"lines", FileLines),
    (b"flush", FileFlush),
    (b"seek", FileSeek),
    (b"close", FileClose),
    (b"setvbuf", FileSetvbuf),
];
const META: &[(&[u8], lua_CFunction)] = &[
    (b"__gc", FileGc),
    (b"__close", FileGc),
    (b"__tostring", FileToString),
];

// Keep just the raw state pointer across a VM call or a host closef. The
// stack can move and callbacks can collect garbage or raise a Lua error.
struct Io(*mut lua_State);

impl Io {
    fn state(&mut self) -> &mut lua_State {
        unsafe { &mut *self.0 }
    }

    fn reserve(&mut self, extra: usize) -> Lua<()> {
        check(unsafe {
            rs_aux_checkstack_impl(self.0, extra as c_int, c"too many arguments".as_ptr())
        })
    }

    fn string(&mut self, arg: c_int, def: Option<&'static CStr>) -> Lua<(Str, usize)> {
        let mut ptr = null();
        let mut len = 0;
        check(unsafe {
            rs_aux_string_impl(
                self.0,
                arg,
                def.is_some(),
                def.map_or(null(), CStr::as_ptr),
                &mut len,
                &mut ptr,
            )
        })?;
        Ok((ptr, len))
    }

    fn integer(&mut self, arg: c_int, def: Option<i64>) -> Lua<i64> {
        let mut value = 0;
        check(unsafe {
            rs_aux_integer_impl(self.0, arg, def.is_some(), def.unwrap_or(0), &mut value)
        })?;
        Ok(value)
    }

    fn option(&mut self, names: [&CStr; 3], default: Option<&CStr>) -> Lua<c_int> {
        let [a, b, c] = names.map(CStr::as_ptr);
        let options = [a, b, c, null()];
        let mut value = 0;
        check(unsafe {
            rs_aux_checkoption_impl(
                self.0,
                2,
                default.map_or(null(), CStr::as_ptr),
                options.as_ptr(),
                &mut value,
            )
        })?;
        Ok(value)
    }

    #[cold]
    fn bad(&mut self, arg: c_int, message: &'static [u8]) -> c_int {
        unsafe { arg_error(self.0, arg, message) }
    }

    #[cold]
    fn fail(&mut self, parts: &[&[u8]]) -> c_int {
        let s = self.state();
        let mut buf = Buffer::new(s.allocator());
        if let Some((name, line)) = s.caller_location(1) {
            let n = name.iter().position(|&b| b == 0).unwrap_or(name.len());
            if !buf.add(&name[..n]) || !buf.add(format!(":{line}: ").as_bytes()) {
                return memory(s);
            }
        }
        if parts.iter().any(|p| !buf.add(p)) {
            return memory(s);
        }
        error(s, buf.bytes())
    }

    fn bytes(&mut self, bytes: &[u8]) -> Lua<TValue> {
        let s = self.state();
        s.api_string(bytes).ok_or_else(|| memory(s))
    }

    fn push_bytes(&mut self, bytes: &[u8]) -> Results {
        let s = self.state();
        let value = s.api_string(bytes).ok_or_else(|| memory(s))?;
        s.push(value);
        s.luaC_checkGC();
        Ok(1)
    }

    fn set(&mut self, obj: TValue, name: &[u8], v: TValue) -> Lua<()> {
        let key = self.bytes(name)?;
        unsafe { luaV_set(self.0, obj, key, v) }
    }

    fn registry_value(&mut self, name: &[u8]) -> Lua<TValue> {
        let registry = self.state().registry();
        let key = self.bytes(name)?;
        let v = unsafe { luaV_get(self.0, registry, key) }?;
        self.state().push(v);
        Ok(v)
    }

    fn functions(&mut self, t: TValue, funcs: &[(&[u8], lua_CFunction)]) -> Lua<()> {
        for &(name, callback) in funcs {
            let s = self.state();
            let f = s.luaF_newCclosure(callback, 0).ok_or_else(|| memory(s))?;
            self.set(t, name, f)?;
        }
        Ok(())
    }

    fn table(&mut self, funcs: &[(&[u8], lua_CFunction)]) -> Lua<TValue> {
        let s = self.state();
        let t = s
            .create_table::<true>(0, funcs.len())
            .ok_or_else(|| memory(s))?;
        s.push(t);
        self.functions(t, funcs)?;
        Ok(t)
    }

    fn register(&mut self) -> Results {
        let library = self.table(LIBRARY)?;
        let mut created = 0;
        check(unsafe { rs_luaL_newmetatable_impl(self.0, FILE_HANDLE.as_ptr(), &mut created) })?;
        let mt = self.state().stack_value(-1).unwrap();
        self.set(mt, b"__index", TValue::boolean(false))?;
        self.functions(mt, META)?;
        let methods = self.table(METHODS)?;
        self.set(mt, b"__index", methods)?;
        self.state().pop_slots(2);
        self.standard(
            library,
            unsafe { super::stream!(stdin, 0) },
            b"stdin",
            Some(INPUT),
        )?;
        self.standard(
            library,
            unsafe { super::stream!(stdout, 1) },
            b"stdout",
            Some(OUTPUT),
        )?;
        self.standard(
            library,
            unsafe { super::stream!(stderr, 2) },
            b"stderr",
            None,
        )?;
        self.state().luaC_checkGC();
        Ok(1)
    }

    fn standard(&mut self, t: TValue, file: File, name: &[u8], key: Option<&[u8]>) -> Lua<()> {
        let (v, p) = self.new_handle()?;
        unsafe {
            *p = luaL_Stream {
                f: file,
                closef: Some(NoClose),
            }
        }
        if let Some(key) = key {
            let reg = self.state().registry();
            self.set(reg, key, v)?;
        }
        self.set(t, name, v)?;
        self.state().pop_slots(1);
        Ok(())
    }

    // Attach the metatable to a closed, rooted handle before acquiring a
    // descriptor. No allocation or callback intervenes after a successful open.
    fn new_handle(&mut self) -> Lua<(TValue, *mut luaL_Stream)> {
        let s = self.state();
        let value = s
            .try_alloc(|s| s.luaS_newudata(size_of::<luaL_Stream>(), 0))
            .ok_or_else(|| memory(s))?;
        s.push(value);
        let p = value.user_pointer().unwrap().cast::<luaL_Stream>();
        unsafe {
            p.write(luaL_Stream {
                f: null_mut(),
                closef: None,
            })
        };
        s.luaC_checkGC();
        check(unsafe { rs_luaL_setmetatable_impl(self.0, FILE_HANDLE.as_ptr()) })?;
        Ok((value, p))
    }

    fn test_handle(&mut self, index: c_int) -> Lua<Option<*mut luaL_Stream>> {
        // A foreign implementation may append fields to luaL_Stream.
        // Refuse light userdata or a smaller payload with a borrowed metatable.
        let v = self.state().value(index);
        if !v.and_then(TValue::userdata).is_some_and(
            |p| unsafe { crate::core::luserdata::Udata::len(p) } >= size_of::<luaL_Stream>(),
        ) {
            return Ok(None);
        }
        let mut p = null_mut();
        check(unsafe { rs_aux_udata_impl(self.0, index, FILE_HANDLE.as_ptr(), 0, &mut p) })?;
        Ok((!p.is_null()).then_some(p.cast()))
    }

    fn handle(&mut self, index: c_int) -> Lua<*mut luaL_Stream> {
        self.test_handle(index)?
            .ok_or_else(|| unsafe { type_error(self.0, index, FILE_HANDLE.to_bytes()) })
    }

    fn file(&mut self) -> Lua<File> {
        let p = self.handle(1)?;
        if unsafe { (*p).closef.is_none() || (*p).f.is_null() } {
            return Err(self.fail(&[b"attempt to use a closed file"]));
        }
        Ok(unsafe { (*p).f })
    }

    fn file_type(&mut self) -> Results {
        if self.state().stack_value(1).is_none() {
            return Err(self.bad(1, b"value expected"));
        }
        match self.test_handle(1)? {
            None => {
                self.state().push(TValue::NIL);
                Ok(1)
            }
            Some(p) if unsafe { (*p).closef.is_none() } => self.push_bytes(b"closed file"),
            Some(_) => self.push_bytes(b"file"),
        }
    }

    fn tostring(&mut self) -> Results {
        let p = self.handle(1)?;
        if unsafe { (*p).closef.is_none() } {
            return self.push_bytes(b"file (closed)");
        }
        let mut buf = [0u8; 64];
        let n = unsafe {
            snprintf(
                buf.as_mut_ptr().cast(),
                buf.len(),
                c"file (%p)".as_ptr(),
                (*p).f,
            )
        };
        if let Some(text) = buf.get(..n as usize) {
            self.push_bytes(text)
        } else {
            Err(memory(self.state()))
        }
    }

    fn close_handle(&mut self, p: *mut luaL_Stream) -> Results {
        let Some(close) = (unsafe { (*p).closef.take() }) else {
            return Err(self.fail(&[b"attempt to use a closed file"]));
        };
        // This is a direct callback with the calling function's stack,
        // including any extra arguments. Mark closed even if closef throws.
        unsafe { invoke_c(self.0, close) }.map(|n| n as c_int)
    }

    fn close(&mut self, default: bool) -> Results {
        if default && self.state().stack_value(1).is_none() {
            self.registry_value(OUTPUT)?;
        }
        let p = self.handle(1)?;
        if unsafe { (*p).closef.is_none() || (*p).f.is_null() } {
            return Err(self.fail(&[b"attempt to use a closed file"]));
        }
        self.close_handle(p)
    }

    fn gc(&mut self) -> Results {
        let p = self.handle(1)?;
        if unsafe { (*p).closef.is_some() && !(*p).f.is_null() } {
            self.close_handle(p)?;
        }
        Ok(0)
    }

    fn finish(&mut self, pipe: bool) -> Results {
        let p = self.handle(1)?;
        let file = unsafe { (*p).f };
        clear_errno();
        if pipe {
            let status = unsafe { pclose(file) };
            exec_result(self.state(), status, errno())
        } else {
            let ok = unsafe { fclose(file) } == 0;
            file_result(self.state(), ok, None, errno())
        }
    }

    fn noclose(&mut self) -> Results {
        let p = self.handle(1)?;
        unsafe { (*p).closef = Some(NoClose) }
        self.state().push(TValue::NIL);
        self.push_bytes(b"cannot close standard file")?;
        Ok(2)
    }

    fn open(&mut self, pipe: bool) -> Results {
        let name = self.string(1, None)?.0;
        let mode = self.string(2, Some(c"r"))?.0;
        let (_, p) = self.new_handle()?;
        let bytes = unsafe { CStr::from_ptr(mode) }.to_bytes();
        let valid = if pipe {
            matches!(bytes, b"r" | b"w")
        } else if let [b'r' | b'w' | b'a', rest @ ..] = bytes {
            rest.strip_prefix(b"+")
                .unwrap_or(rest)
                .iter()
                .all(|&c| c == b'b')
        } else {
            false
        };
        if !valid {
            return Err(self.bad(2, b"invalid mode"));
        }
        clear_errno();
        let file = unsafe {
            if pipe {
                fflush(null_mut());
                popen(name, mode)
            } else {
                fopen(name, mode)
            }
        };
        if file.is_null() {
            let code = errno();
            return file_result(
                self.state(),
                false,
                Some(unsafe { CStr::from_ptr(name) }),
                code,
            );
        }
        unsafe {
            *p = luaL_Stream {
                f: file,
                closef: Some(if pipe { ClosePipe } else { CloseFile }),
            }
        }
        Ok(1)
    }

    fn tmpfile(&mut self) -> Results {
        let (_, p) = self.new_handle()?;
        clear_errno();
        let file = unsafe { tmpfile() };
        if file.is_null() {
            return file_result(self.state(), false, None, errno());
        }
        unsafe {
            *p = luaL_Stream {
                f: file,
                closef: Some(CloseFile),
            }
        }
        Ok(1)
    }

    // input/output/lines raise an error where open would return a triple.
    fn open_checked(&mut self, mode: &CStr) -> Lua<(TValue, *mut luaL_Stream)> {
        let name = self.string(1, None)?.0;
        let (value, p) = self.new_handle()?;
        let file = unsafe { fopen(name, mode.as_ptr()) };
        if file.is_null() {
            let msg = unsafe { CStr::from_ptr(strerror(errno())) }.to_bytes();
            let path = unsafe { CStr::from_ptr(name) }.to_bytes();
            return Err(self.fail(&[b"cannot open file '", path, b"' (", msg, b")"]));
        }
        unsafe {
            *p = luaL_Stream {
                f: file,
                closef: Some(CloseFile),
            }
        }
        Ok((value, p))
    }

    fn default_stream(&mut self, key: &[u8], mode: &CStr) -> Results {
        if let Some(v) = self.state().stack_value(1).filter(|v| v.tt != LUA_TNIL) {
            let value = if matches!(v.tt & 15, LUA_TSTRING | LUA_TNUMBER) {
                self.open_checked(mode)?.0
            } else {
                self.file()?;
                v
            };
            let registry = self.state().registry();
            self.set(registry, key, value)?;
        }
        self.registry_value(key)?;
        Ok(1)
    }

    fn default_file(&mut self, key: &[u8]) -> Lua<File> {
        self.registry_value(key)?;
        let p = self.handle(-1)?;
        if unsafe { (*p).closef.is_none() || (*p).f.is_null() } {
            return Err(self.fail(&[b"default ", &key[4..], b" file is closed"]));
        }
        Ok(unsafe { (*p).f })
    }

    fn flush(&mut self, default: bool) -> Results {
        let file = if default {
            self.default_file(OUTPUT)?
        } else {
            self.file()?
        };
        clear_errno();
        let ok = unsafe { fflush(file) } == 0;
        file_result(self.state(), ok, None, errno())
    }

    fn seek(&mut self) -> Results {
        let file = self.file()?;
        let mode = self.option([c"set", c"cur", c"end"], Some(c"cur"))?;
        let offset = self.integer(3, Some(0))?;
        clear_errno();
        if unsafe { fseeko(file, offset, mode) } != 0 {
            return file_result(self.state(), false, None, errno());
        }
        self.state().push(TValue::integer(unsafe { ftello(file) }));
        Ok(1)
    }

    fn setvbuf(&mut self) -> Results {
        let file = self.file()?;
        let which = self.option([c"no", c"full", c"line"], None)?;
        let size = self.integer(3, Some(BLOCK as i64))?;
        // _IONBF, _IOFBF, _IOLBF
        #[cfg(windows)]
        let mode = [4, 0, 0x40][which as usize];
        #[cfg(not(windows))]
        let mode = [2, 0, 1][which as usize];
        clear_errno();
        let ok = unsafe { setvbuf(file, null_mut(), mode, size as usize) } == 0;
        file_result(self.state(), ok, None, errno())
    }

    fn write(&mut self, default: bool) -> Results {
        let s = self.state();
        let end = (s.top_index() - s.base_index()) as c_int;
        let (file, first) = if default {
            (self.default_file(OUTPUT)?, 1)
        } else {
            let file = self.file()?;
            let s = self.state();
            s.push(s.slot(s.base_index()));
            (file, 2)
        };
        let mut written = 0usize;
        clear_errno();
        for arg in first..=end {
            let v = self.state().stack_value(arg).unwrap();
            let mut number = [0; 64];
            let (data, len) = match v.luaO_tostringbuff(&mut number) {
                Some(len) => (number.as_ptr().cast(), len),
                None => self.string(arg, None)?,
            };
            let n = unsafe { fwrite(data.cast(), 1, len, file) };
            written = written.wrapping_add(n);
            if n != len {
                let count = file_result(self.state(), false, None, errno())?;
                self.state().push(TValue::integer(written as i64));
                return Ok(count + 1);
            }
        }
        Ok(1) // the handle is already on top
    }

    fn lines(&mut self, default: bool) -> Results {
        let mut owned = None;
        if default {
            let s = self.state();
            if s.top_index() == s.base_index() {
                s.push(TValue::NIL);
            }
            let handle = if s.slot(s.base_index()).tt == LUA_TNIL {
                self.registry_value(INPUT)?
            } else {
                let (v, p) = self.open_checked(c"r")?;
                owned = Some(p);
                v
            };
            let s = self.state();
            s.pop_slots(1);
            s.put(s.base_index(), handle);
        }
        if owned.is_none() {
            self.file()?;
        }
        let result = self.make_iterator(owned.is_some());
        // If the closure allocation fails, this fresh stream has not escaped.
        if let Some(p) = owned
            && result.is_err()
            && unsafe { (*p).closef.take().is_some() }
        {
            unsafe { fclose((*p).f) };
        }
        result
    }

    fn make_iterator(&mut self, close: bool) -> Results {
        let s = self.state();
        let nargs = s.top_index() - s.base_index() - 1;
        if nargs > MAX_FORMATS {
            return Err(self.bad(MAX_FORMATS as c_int + 2, b"too many arguments"));
        }
        let file = s.slot(s.base_index());
        // The iterator captures file, format count, close flag and formats.
        // Leave the file in slot one for the optional fourth return value.
        let first = s.base_index() + 1;
        let end = s.top_index();
        s.set_top(end + 3);
        for i in (first..end).rev() {
            s.put(i + 3, s.slot(i));
        }
        s.put(first, file);
        s.put(first + 1, TValue::integer(nargs as i64));
        s.put(first + 2, TValue::boolean(close));
        let iter = s
            .luaF_newCclosure(ReadLine, (nargs + 3) as u8)
            .ok_or_else(|| memory(s))?;
        s.push(iter);
        if close {
            s.push(TValue::NIL);
            s.push(TValue::NIL);
            s.push(file);
        }
        s.luaC_checkGC();
        Ok(if close { 4 } else { 1 })
    }

    fn iterate(&mut self) -> Results {
        let p = self.handle(LUA_REGISTRYINDEX - 1)?;
        if unsafe { (*p).closef.is_none() || (*p).f.is_null() } {
            return Err(self.fail(&[b"file is already closed"]));
        }
        let Some(n) = self
            .state()
            .value(LUA_REGISTRYINDEX - 2)
            .and_then(TValue::to_integer)
            .filter(|&n| (0..=MAX_FORMATS as i64).contains(&n))
        else {
            return Err(self.fail(&[b"invalid lines iterator"]));
        };
        let s = self.state();
        s.set_top(s.base_index() + 1);
        self.reserve(n as usize)?;
        let s = self.state();
        for i in 0..n as c_int {
            s.push(s.value(LUA_REGISTRYINDEX - 4 - i).unwrap_or(TValue::NIL));
        }
        let count = self.read_from(unsafe { (*p).f }, 2)?;
        let s = self.state();
        let at = s.top_index() - count as usize;
        if s.slot(at).truth() {
            return Ok(count);
        }
        if count > 1 {
            let msg = s.slot(at + 1).string().unwrap();
            let bytes = unsafe { CStr::from_ptr(string_view(msg).as_ptr().cast()) }.to_bytes();
            return Err(self.fail(&[bytes]));
        }
        if s.value(LUA_REGISTRYINDEX - 3).is_some_and(TValue::truth) {
            let file = s.value(LUA_REGISTRYINDEX - 1).unwrap();
            s.set_top(s.base_index());
            s.push(file);
            self.close_handle(p)?;
        }
        Ok(0)
    }

    fn read(&mut self, default: bool) -> Results {
        if default {
            let file = self.default_file(INPUT)?;
            self.read_from(file, 1)
        } else {
            let file = self.file()?;
            self.read_from(file, 2)
        }
    }

    fn format(&mut self, arg: c_int) -> Lua<Format> {
        if self
            .state()
            .stack_value(arg)
            .is_some_and(|v| v.tt & 15 == LUA_TNUMBER)
        {
            return Ok(Format::Bytes(self.integer(arg, None)? as usize));
        }
        let p = self.string(arg, None)?.0;
        let fmt = unsafe { CStr::from_ptr(p) }.to_bytes();
        // Lua examines just one byte after an optional compatibility '*'.
        match fmt.strip_prefix(b"*").unwrap_or(fmt).first() {
            Some(b'n') => Ok(Format::Number),
            Some(b'l') => Ok(Format::Line(false)),
            Some(b'L') => Ok(Format::Line(true)),
            Some(b'a') => Ok(Format::All),
            _ => Err(self.bad(arg, b"invalid format")),
        }
    }

    fn read_from(&mut self, file: File, first: c_int) -> Results {
        let s = self.state();
        let nargs = s.top_index() - s.base_index() - 1;
        unsafe { clearerr(file) };
        clear_errno();
        if nargs > 0 {
            self.reserve(nargs + LUA_MINSTACK)?;
        }
        let mut count = 0;
        for i in 0..nargs.max(1) {
            let fmt = if nargs == 0 {
                Format::Line(false)
            } else {
                self.format(first + i as c_int)?
            };
            let value = self.read_item(file, fmt)?;
            let s = self.state();
            s.push(value);
            s.luaC_checkGC();
            count += 1;
            if value.tt == LUA_TNIL {
                break;
            }
        }
        if unsafe { ferror(file) } != 0 {
            return file_result(self.state(), false, None, errno());
        }
        Ok(count)
    }

    fn read_item(&mut self, file: File, format: Format) -> Lua<TValue> {
        let count = match format {
            Format::Number => return Ok(read_number(file)),
            Format::Bytes(0) => {
                let c = unsafe { getc(file) };
                if c < 0 {
                    return Ok(TValue::NIL);
                }
                unsafe { ungetc(c, file) };
                let s = self.state();
                return s.api_string(b"").ok_or_else(|| memory(s));
            }
            Format::Bytes(n) => n,
            Format::Line(_) | Format::All => BLOCK,
        };
        let mut out = Buffer::new(self.state().allocator());
        let mut newline = false;
        loop {
            if count >= isize::MAX as usize - out.len {
                return Err(self.fail(&[b"resulting string too large"]));
            }
            // prepare leaves the prefix intact on failure. Never retry fread.
            let s = self.state();
            let dest = s
                .try_alloc(|_| out.prepare(count))
                .ok_or_else(|| memory(s))?;
            let n = if let Format::Line(keep) = format {
                let mut i = 0;
                // No allocation, Lua call or return while the stream is locked.
                unsafe {
                    flockfile(file);
                    while i < count {
                        let c = getc_unlocked(file);
                        if c < 0 {
                            break;
                        }
                        if c == c_int::from(b'\n') {
                            newline = true;
                            if keep {
                                dest.add(i).write(b'\n');
                                i += 1;
                            }
                            break;
                        }
                        dest.add(i).write(c as u8);
                        i += 1;
                    }
                    funlockfile(file);
                }
                i
            } else {
                unsafe { fread(dest.cast(), 1, count, file) }
            };
            out.len += n;
            if n < count || newline || matches!(format, Format::Bytes(_)) {
                break;
            }
        }
        if out.len == 0 && !newline && !matches!(format, Format::All) {
            Ok(TValue::NIL)
        } else {
            let s = self.state();
            s.api_string(out.bytes()).ok_or_else(|| memory(s))
        }
    }
}

enum Format {
    Number,
    Line(bool),
    Bytes(usize),
    All,
}

// Only the initialized prefix becomes a Lua string. A huge count is
// checked before allocating, and every failure releases temporary storage.
struct Buffer {
    alloc: Allocator,
    inline: [u8; BLOCK],
    heap: *mut u8,
    capacity: usize,
    len: usize,
}

impl Buffer {
    fn new(alloc: Allocator) -> Self {
        Self {
            alloc,
            inline: [0; BLOCK],
            heap: null_mut(),
            capacity: BLOCK,
            len: 0,
        }
    }

    fn prepare(&mut self, extra: usize) -> Option<*mut u8> {
        if extra > self.capacity - self.len {
            let wanted = self.len.checked_add(extra)?.checked_add(1)?;
            let cap = wanted.max(self.capacity.saturating_add(self.capacity / 2));
            let old = if self.heap.is_null() {
                0
            } else {
                self.capacity
            };
            let p = unsafe { self.alloc.resize(self.heap, old, cap) };
            if p.is_null() {
                return None;
            }
            if self.heap.is_null() {
                unsafe { ptr::copy_nonoverlapping(self.inline.as_ptr(), p, self.len) }
            }
            self.heap = p;
            self.capacity = cap;
        }
        let start = if self.heap.is_null() {
            self.inline.as_mut_ptr()
        } else {
            self.heap
        };
        Some(unsafe { start.add(self.len) })
    }

    fn bytes(&self) -> &[u8] {
        if self.heap.is_null() {
            &self.inline[..self.len]
        } else {
            unsafe { std::slice::from_raw_parts(self.heap, self.len) }
        }
    }

    fn add(&mut self, bytes: &[u8]) -> bool {
        let Some(p) = self.prepare(bytes.len()) else {
            return false;
        };
        unsafe { ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len()) };
        self.len += bytes.len();
        true
    }
}

impl Drop for Buffer {
    fn drop(&mut self) {
        if !self.heap.is_null() {
            unsafe { self.alloc.resize(self.heap, self.capacity, 0) };
        }
    }
}

// Number reads consume a maximal numeral prefix and push back exactly
// one lookahead byte, including on malformed or overlong input.
const MAX_NUMBER: usize = 200;
struct Numeral {
    file: File,
    next: c_int,
    bytes: [u8; MAX_NUMBER + 1],
    len: usize,
    overflow: bool,
}

impl Numeral {
    fn advance(&mut self) -> bool {
        if self.len == MAX_NUMBER {
            self.overflow = true;
            return false;
        }
        self.bytes[self.len] = self.next as u8;
        self.len += 1;
        self.next = unsafe { getc_unlocked(self.file) };
        true
    }

    fn take(&mut self, a: u8, b: u8) -> bool {
        (self.next == c_int::from(a) || self.next == c_int::from(b)) && self.advance()
    }

    fn digits(&mut self, hex: bool) -> usize {
        let start = self.len;
        while let Ok(ch) = u8::try_from(self.next) {
            if !(ch.is_ascii_digit() || hex && ch.is_ascii_hexdigit()) || !self.advance() {
                break;
            }
        }
        self.len - start
    }
}

fn read_number(file: File) -> TValue {
    let decimal = decimal_point();
    let mut num = Numeral {
        file,
        next: 0,
        bytes: [0; MAX_NUMBER + 1],
        len: 0,
        overflow: false,
    };
    unsafe { flockfile(file) };
    loop {
        num.next = unsafe { getc_unlocked(file) };
        if unsafe { isspace(num.next) } == 0 {
            break;
        }
    }
    num.take(b'-', b'+');
    let zero = num.take(b'0', b'0');
    let hex = zero && num.take(b'x', b'X');
    let mut count = usize::from(zero && !hex) + num.digits(hex);
    if num.take(decimal, b'.') {
        count += num.digits(hex);
    }
    let exponent = if hex { b"pP" } else { b"eE" };
    if count > 0 && num.take(exponent[0], exponent[1]) {
        num.take(b'-', b'+');
        num.digits(false);
    }
    unsafe {
        ungetc(num.next, file);
        funlockfile(file);
    }
    if num.overflow || count == 0 {
        return TValue::NIL;
    }
    luaO_str2num(&num.bytes[..num.len]).unwrap_or(TValue::NIL)
}

#[cfg_attr(feature = "c-api", unsafe(no_mangle))]
pub(super) unsafe extern "C" fn rs_io_module(l: *mut lua_State) -> c_int {
    Io(l).register().unwrap_or_else(|rc| -rc)
}
