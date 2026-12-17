//! Public Lua ABI entry points. Keep VM operations in core.
//! The legacy compiler-only build still exports a subset of the API.
mod stack;
mod state;
mod value;

#[cfg(feature = "c-api")]
mod debug;
mod gc;
mod table;
#[cfg(feature = "c-api")]
mod thread;
mod upvalue;
mod userdata;
