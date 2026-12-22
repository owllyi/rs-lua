//! File entry point for the auxiliary library. File preambles are not
//! recognized by luaL_loadbufferx or lua_load.
use crate::{BinaryChunk, core::lstate::lua_State};
use std::{
    ffi::{CStr, c_char, c_int, c_void},
    io,
};

const LUA_ERRFILE: c_int = 6;
const LUA_ERRMEM: c_int = 4;

unsafe extern "C" {
    // Use the host's C stream, including earlier buffered reads and ungetc.
    #[cfg_attr(target_os = "macos", link_name = "__stdinp")]
    #[cfg(not(windows))]
    static mut stdin: *mut c_void;
    fn fopen(path: *const c_char, mode: *const c_char) -> *mut c_void;
    fn fread(p: *mut c_void, size: usize, count: usize, file: *mut c_void) -> usize;
    fn ferror(file: *mut c_void) -> c_int;
    fn fclose(file: *mut c_void) -> c_int;
}

enum ReadError {
    Open(io::Error),
    Read,
    Memory,
}

unsafe fn read_all(stream: *mut c_void) -> Result<Vec<u8>, ReadError> {
    let mut input = Vec::new();
    let mut block = [0u8; 8192];
    loop {
        let n = unsafe { fread(block.as_mut_ptr().cast(), 1, block.len(), stream) };
        if unsafe { ferror(stream) } != 0 {
            return Err(ReadError::Read);
        }
        input.try_reserve(n).map_err(|_| ReadError::Memory)?;
        input.extend_from_slice(&block[..n]);
        if n < block.len() {
            return Ok(input);
        }
    }
}

fn file_error(s: &mut lua_State, file: &[u8], error: ReadError) -> c_int {
    let message = match error {
        ReadError::Open(error) => {
            let text = error.to_string();
            let reason = text.split(" (os error ").next().unwrap();
            [b"cannot open ", file, b": ", reason.as_bytes()].concat()
        }
        ReadError::Read => [b"cannot read ", file].concat(),
        ReadError::Memory => {
            s.push(s.heap.memerrmsg);
            return LUA_ERRMEM;
        }
    };
    if let Some(v) = s.api_string(&message) {
        s.push(v);
        LUA_ERRFILE
    } else {
        s.push(s.heap.memerrmsg);
        LUA_ERRMEM
    }
}

#[cfg(any(feature = "c-api", not(feature = "rust-api")))]
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn luaL_loadfilex(
    l: *mut lua_State,
    filename: *const c_char,
    mode: *const c_char,
) -> c_int {
    let l = crate::core::active::resolve(l);
    unsafe { luaL_loadfilex_impl(l, filename, mode) }
}

pub(crate) unsafe fn luaL_loadfilex_impl(
    l: *mut lua_State,
    filename: *const c_char,
    mode: *const c_char,
) -> c_int {
    unsafe { load_file(l, filename, mode) }.unwrap_or_else(|status| status)
}

// Parser statuses are ordinary loadfile results. Failure to allocate
// the file diagnostic itself must propagate through the caller's pcall.
pub(super) unsafe fn load_file(
    l: *mut lua_State,
    filename: *const c_char,
    mode: *const c_char,
) -> Result<c_int, c_int> {
    let (name, input) = if filename.is_null() {
        (b"=stdin\0".to_vec(), unsafe {
            read_all(super::stream!(stdin, 0))
        })
    } else {
        let name = [
            b"@",
            unsafe { CStr::from_ptr(filename) }.to_bytes_with_nul(),
        ]
        .concat();
        // Keep the original file open in binary mode throughout, so a
        // signature after an optional # line needs no seek or second open.
        let stream = unsafe { fopen(filename, c"rb".as_ptr()) };
        let input = if stream.is_null() {
            Err(ReadError::Open(io::Error::last_os_error()))
        } else {
            let result = unsafe { read_all(stream) };
            unsafe { fclose(stream) };
            result
        };
        (name, input)
    };
    let s = unsafe { &mut *l };
    match input {
        Ok(bytes) => Ok(unsafe {
            s.load_buffer(
                BinaryChunk::file_payload(&bytes),
                name.as_ptr().cast(),
                mode,
            )
        }),
        Err(e) => match file_error(s, &name[1..name.len() - 1], e) {
            LUA_ERRMEM => Err(LUA_ERRMEM),
            status => Ok(status),
        },
    }
}
