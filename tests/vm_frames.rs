#![cfg(feature = "rust-api")]
use rs_lua::rust_api::{Lua, Result};

#[test]
fn resume_close_preserves_open_results_and_hook_pc() -> Result<()> {
    Lua::new()?.exec(include_str!("vm_frame_lifetime.lua"))
}
