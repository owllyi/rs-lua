use rs_lua::rust_api::{Lua, LuaFunction, Result};

fn main() -> Result<()> {
    let mut lua = Lua::new()?;
    let args: Vec<_> = std::env::args().skip(1).collect();
    let (c, rust) = lua.eval_with::<(LuaFunction, LuaFunction)>(
        include_str!("check.lua"),
        (&args[0], &args[1], &args[2]),
    )?;
    lua.collect_garbage();
    for f in [c, rust] {
        let err = f.call::<()>(&mut lua, (0, 2, 1)).unwrap_err();
        assert!(err.message().contains("empty interval"));
        assert_eq!(f.call::<(i64, bool)>(&mut lua, (42, 0, 40))?, (40, true));
    }
    Ok(())
}
