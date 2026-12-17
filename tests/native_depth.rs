#![cfg(feature = "rust-api")]
use rs_lua::rust_api::*;
use std::collections::HashMap;

// Delegate each layer to the public collection conversion. Both representations
// encode the same Lua table with a single entry at integer key 1.
#[derive(Debug)]
struct Layers<const MAP: bool>(u8);

impl<const MAP: bool> IntoLua for Layers<MAP> {
    fn into_lua(self, cx: &mut Context<'_>) -> Result<Value> {
        if self.0 == 0 {
            return 42_i64.into_lua(cx);
        }
        let inner = Self(self.0 - 1);
        if MAP {
            HashMap::from([(1_i64, inner)]).into_lua(cx)
        } else {
            vec![inner].into_lua(cx)
        }
    }
}

impl<const MAP: bool> FromLua for Layers<MAP> {
    fn from_lua(value: Value, cx: &mut Context<'_>) -> Result<Self> {
        if let Value::Integer(42) = value {
            return Ok(Self(0));
        }
        let inner = if MAP {
            HashMap::<i64, Self>::from_lua(value, cx)?[&1].0
        } else {
            Vec::<Self>::from_lua(value, cx)?[0].0
        };
        Ok(Self(1 + inner))
    }
}

fn check<const MAP: bool>() -> Result<()> {
    let mut lua = Lua::new()?;
    let echo = lua.load("entered = true; return ...")?;
    assert_eq!(echo.call::<Layers<MAP>>(&mut lua, Layers::<MAP>(64))?.0, 64);
    let e = lua
        .eval::<Layers<MAP>>("local v=42; for i=1,65 do v={v} end; return v")
        .unwrap_err();
    assert_eq!(e.kind(), ErrorKind::Conversion);
    lua.exec("entered=nil")?;
    let e = echo.call::<()>(&mut lua, Layers::<MAP>(65)).unwrap_err();
    assert_eq!(e.kind(), ErrorKind::Conversion);
    lua.exec("assert(entered == nil)")?;
    assert_eq!(echo.call::<Layers<MAP>>(&mut lua, Layers::<MAP>(1))?.0, 1);
    Ok(())
}

#[test]
fn array_depth_is_symmetric() -> Result<()> {
    check::<false>()
}

#[test]
fn map_depth_is_symmetric() -> Result<()> {
    check::<true>()
}
