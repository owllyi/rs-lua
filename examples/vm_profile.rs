//! Read a setup chunk returning a function, measure one call before VM teardown.
use rs_lua::{Lua, LuaFunction, profile};
use std::io::{self, Read};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut source = Vec::new();
    io::stdin().read_to_end(&mut source)?;
    let mut lua = Lua::new()?;
    let sample: LuaFunction = lua.eval(source)?;
    profile::reset();
    let checksum: i64 = sample.call(&mut lua, ())?;
    profile::report();
    println!("{checksum}");
    Ok(())
}
