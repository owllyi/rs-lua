pub(crate) mod active;
pub(crate) mod lapi;
pub(crate) mod lmem;
pub(crate) mod lstate;

#[cfg(any(feature = "c-api", feature = "rust-api"))]
pub(crate) mod ldo;
#[cfg(any(feature = "c-api", feature = "rust-api"))]
pub(crate) mod lresume;

pub(crate) mod ldump;
pub(crate) mod lfunc;
pub(crate) mod lundump;
pub(crate) mod lvm;
pub(crate) mod lzio;

mod lgc;
pub(crate) use lgc::GcRequest;
pub(crate) mod lgcparams;
pub(crate) mod llex;
pub(crate) mod lobject;
mod lstring;
#[cfg(any(feature = "c-api", feature = "rust-api"))]
pub(crate) use lstring::MAXSHORTLEN;
pub(crate) use lstring::view as string_view;
mod ltable;
#[cfg(any(feature = "c-api", not(feature = "rust-api")))]
pub(crate) use ltable::Table;
pub(crate) mod upvalue;

mod lcode;
mod lparser;

mod ldebug;
#[cfg(any(feature = "c-api", feature = "rust-api"))]
pub(crate) mod ltm;

mod lfile;
#[cfg(any(feature = "c-api", feature = "rust-api"))]
pub(crate) mod lhooks;
mod luac;
pub(crate) mod luserdata;

#[cfg(feature = "proto-probe")]
mod proto_probe;
