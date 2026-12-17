#[cfg(windows)]
unsafe extern "C" {
    fn __acrt_iob_func(index: u32) -> *mut std::ffi::c_void;
}

macro_rules! stream {
    ($name:ident, $index:literal) => {{
        #[cfg(windows)]
        {
            super::__acrt_iob_func($index)
        }
        #[cfg(not(windows))]
        {
            $name
        }
    }};
}
use stream;

pub(crate) mod lauxlib;
#[cfg(any(feature = "c-api", feature = "rust-api"))]
pub(crate) mod lbaselib;
#[cfg(any(feature = "c-api", feature = "rust-api"))]
mod lbuffer;
#[cfg(any(feature = "c-api", feature = "rust-api"))]
pub(crate) mod lcheck;
#[cfg(any(feature = "c-api", feature = "rust-api"))]
pub(crate) mod lcorolib;
#[cfg(any(feature = "c-api", feature = "rust-api"))]
pub(crate) mod lmathlib;
pub(crate) mod loadfile;
#[cfg(any(feature = "c-api", feature = "rust-api"))]
pub(crate) mod loadlib;
#[cfg(any(feature = "c-api", feature = "rust-api"))]
pub(crate) mod lregister;
#[cfg(any(feature = "c-api", feature = "rust-api"))]
pub(crate) mod lstrlib;
#[cfg(any(feature = "c-api", feature = "rust-api"))]
mod ltablib;
#[cfg(any(feature = "c-api", feature = "rust-api"))]
pub(crate) mod lutf8lib;

#[cfg(any(feature = "c-api", feature = "rust-api"))]
pub(crate) mod lauxmeta;
#[cfg(any(feature = "c-api", feature = "rust-api"))]
mod ldblib;
#[cfg(any(feature = "c-api", feature = "rust-api"))]
pub(crate) mod loslib;
#[cfg(any(feature = "c-api", feature = "rust-api"))]
mod traceback;

#[cfg(any(feature = "c-api", feature = "rust-api"))]
mod liolib;

#[cfg(all(feature = "rust-api", feature = "c-api"))]
pub(crate) mod builtin;
