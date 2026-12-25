//! Independent implementation of the Lua 5.5.1 runtime. See README for scope.
#![deny(unsafe_op_in_unsafe_fn)]
#![allow(non_camel_case_types, non_snake_case)]

#[cfg(feature = "vm-profile")]
#[doc(hidden)]
pub mod profile;

macro_rules! count_vm {
    ($event:ident) => {
        count_vm!($event, 1)
    };
    ($event:ident,$n:expr) => {
        #[cfg(feature = "vm-profile")]
        crate::profile::event(crate::profile::Event::$event, $n);
    };
}

#[cfg(any(feature = "c-api", not(feature = "rust-api")))]
mod c_api;
#[cfg_attr(
    not(any(feature = "rust-api", feature = "c-api")),
    expect(dead_code, reason = "standalone luac shares the VM core without either host API")
)]
mod core;
mod defs;
mod ffi;

pub use core::ldump::luaU_dump;
pub use core::lfunc::BinaryChunk;
pub use core::lvm::Dispatch;
pub use core::{
    lfunc::{ChunkError, Proto},
    lundump::luaU_undump,
};
mod libs;
#[cfg(feature = "rust-api")]
pub mod rust_api;
pub use core::llex::{LexStats, SyntaxError, lex_stats};
pub use defs::lopcodes::opcode_name;
#[cfg(feature = "rust-api")]
pub use rust_api::{Lua, LuaFunction, LuaTable};

// Set only by the standalone interpreter. The handler never touches a VM
// pointer or unwinds through an interrupted native frame.
#[doc(hidden)]
pub static CLI_INTERRUPT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
