//! Interactive input for the stand-alone interpreter. Use the same FILE
//! streams as Lua's io library even when no line editor can be loaded.
use super::{CStr, CString, Lua, Result, c_char, c_int, c_void};
use std::io;

unsafe extern "C" {
    #[cfg(windows)]
    fn __acrt_iob_func(index: u32) -> *mut c_void;
    #[cfg(not(windows))]
    #[cfg_attr(target_os = "macos", link_name = "__stdinp")]
    static mut stdin: *mut c_void;
    #[cfg(not(windows))]
    #[cfg_attr(target_os = "macos", link_name = "__stdoutp")]
    static mut stdout: *mut c_void;
    fn fwrite(p: *const c_void, size: usize, count: usize, file: *mut c_void) -> usize;
    fn fflush(file: *mut c_void) -> c_int;
    fn fgets(buf: *mut c_char, n: c_int, file: *mut c_void) -> *mut c_char;
    fn free(p: *mut c_void);
}

pub(super) fn output(text: &[u8]) -> Result<()> {
    #[cfg(windows)]
    let stdout = unsafe { __acrt_iob_func(1) };
    if unsafe {
        fwrite(text.as_ptr().cast(), 1, text.len(), stdout) != text.len() || fflush(stdout) != 0
    } {
        Err(io::Error::last_os_error().to_string().into_bytes())
    } else {
        Ok(())
    }
}

type Read = unsafe extern "C" fn(*const c_char) -> *mut c_char;
type History = unsafe extern "C" fn(*const c_char);

#[derive(Default)]
pub(super) struct Readline {
    read: Option<Read>,
    history: Option<History>,
}

impl Readline {
    #[cfg(target_os = "linux")]
    pub(super) fn load(l: Lua, ignore_env: bool) -> Self {
        #[link(name = "dl")]
        unsafe extern "C" {
            fn dlopen(path: *const c_char, flags: c_int) -> *mut c_void;
            fn dlsym(lib: *mut c_void, name: *const c_char) -> *mut c_void;
        }
        const RTLD_NOW: c_int = 2; // RTLD_LOCAL is the Linux default.
        let mut reader = Self::default();
        let name = if ignore_env {
            None
        } else {
            std::env::var_os("LUA_READLINELIB").map(|s| CString::new(s.as_encoded_bytes()).unwrap())
        };
        let name = name.as_deref().unwrap_or(c"libreadline.so");
        // Keep the optional library loaded for the lifetime of the process.
        // Its functions use the readline(3) ABI, including malloc-owned lines.
        unsafe {
            let lib = dlopen(name.as_ptr(), RTLD_NOW);
            if !lib.is_null() {
                let app = dlsym(lib, c"rl_readline_name".as_ptr()).cast::<*const c_char>();
                if !app.is_null() {
                    app.write(c"lua".as_ptr());
                }
                let history = dlsym(lib, c"add_history".as_ptr());
                if !history.is_null() {
                    reader.history = Some(std::mem::transmute::<*mut c_void, History>(history));
                }
                let read = dlsym(lib, c"readline".as_ptr());
                if !read.is_null() {
                    reader.read = Some(std::mem::transmute::<*mut c_void, Read>(read));
                    return reader;
                }
            }
            super::lua_warning(l, c"unable to load readline library '".as_ptr(), 1);
            super::lua_warning(l, name.as_ptr(), 1);
            super::lua_warning(l, c"'".as_ptr(), 0);
        }
        reader
    }

    #[cfg(not(target_os = "linux"))]
    pub(super) fn load(_: Lua, _: bool) -> Self {
        Self::default()
    }

    pub(super) fn line(&self, prompt: &CStr) -> Result<Option<Vec<u8>>> {
        #[cfg(windows)]
        let stdin = unsafe { __acrt_iob_func(0) };
        let mut buffer = [0; 512]; // LUA_MAXINPUT, including the terminator
        let p = if let Some(read) = self.read {
            unsafe { read(prompt.as_ptr()) }
        } else {
            output(prompt.to_bytes())?;
            unsafe { fgets(buffer.as_mut_ptr(), buffer.len() as c_int, stdin) }
        };
        if p.is_null() {
            return Ok(None);
        }
        let mut line = unsafe { CStr::from_ptr(p) }.to_bytes().to_vec();
        if self.read.is_some() {
            unsafe { free(p.cast()) };
        }
        if line.last() == Some(&b'\n') {
            line.pop();
        }
        Ok(Some(line))
    }

    pub(super) fn save(&self, line: &[u8]) {
        if let Some(history) = self.history
            && !line.is_empty()
        {
            // Input is always taken from NUL-terminated strings.
            let line = CString::new(line).unwrap();
            unsafe { history(line.as_ptr()) };
        }
    }
}
