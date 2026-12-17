#![cfg(feature = "rust-api")]
use rs_lua::rust_api::*;
use std::collections::HashMap;

#[derive(Debug, Eq, Hash, PartialEq)]
struct Header(String);

impl FromLua for Header {
    fn from_lua(value: Value, cx: &mut Context<'_>) -> Result<Self> {
        Ok(Header(String::from_lua(value, cx)?.to_ascii_lowercase()))
    }
}

impl IntoLua for Header {
    fn into_lua(self, cx: &mut Context<'_>) -> Result<Value> {
        self.0.to_ascii_lowercase().into_lua(cx)
    }
}

#[test]
fn normalized_header_collisions_do_not_call_the_target() -> Result<()> {
    let mut lua = Lua::new()?;
    lua.module("headers")?
        .function("size", |fields: HashMap<Header, bool>| fields.len())?
        .register()?;
    let duplicate = lua
        .eval::<HashMap<Header, bool>>("return {Accept=false, accept=false}")
        .unwrap_err();
    assert_eq!(duplicate.kind(), ErrorKind::Duplicate);
    let send = lua.load("entered = true; return require('headers').size(...)")?;
    let collision = HashMap::from([
        (Header("Accept".into()), false),
        (Header("accept".into()), false),
    ]);
    let err = send.call::<usize>(&mut lua, collision).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Duplicate);
    lua.exec(
        r#"
        assert(entered == nil)
        local size = require("headers").size
        local ok, err = pcall(size, {Accept=false, accept=false})
        assert(not ok and err:find("headers.size",1,true) and err:find("argument #1",1,true), err)
        collectgarbage()
        assert(size({Accept=false, encoding=true}) == 2)
    "#,
    )?;
    let distinct = HashMap::from([
        (Header("Accept".into()), false),
        (Header("ETag".into()), true),
    ]);
    assert_eq!(send.call::<usize>(&mut lua, distinct)?, 2);
    Ok(())
}
