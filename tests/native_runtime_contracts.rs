#![cfg(feature = "rust-api")]

use rs_lua::rust_api::{Lua, Result};

#[test]
fn resume_arity() -> Result<()> {
    Lua::new()?.exec(include_str!("resume_arity.lua"))
}

#[test]
fn table_reservation() -> Result<()> {
    Lua::new()?.exec(include_str!("table_reserve.lua"))
}
