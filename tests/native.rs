#![cfg(feature = "rust-api")]
use rs_lua::rust_api::*;
use std::collections::HashMap;

#[test]
fn embed_and_reuse() -> Result<()> {
    let mut lua = Lua::new()?;
    let f = lua.load_named("@example.lua", "local a,b=...; return a+b,nil,a-b")?;
    for i in 1..=512 {
        assert_eq!(
            f.call::<(i64, Option<String>, i32)>(&mut lua, (i, 1))?,
            (i64::from(i) + 1, None, i - 1)
        );
    }
    let all: MultiValue = f.call(&mut lua, (2, 3))?;
    assert!(matches!(
        &all.0[..],
        [Value::Integer(5), Value::Nil, Value::Integer(-1)]
    ));
    assert!(lua.eval::<MultiValue>("return")?.0.is_empty());
    assert_eq!(
        lua.eval_with::<usize>("return select('#', ...)", (None::<u8>, true, None::<u8>))?,
        3
    );
    assert_eq!(
        lua.load_named("@broken.lua", "return +")
            .unwrap_err()
            .kind(),
        ErrorKind::Syntax
    );
    assert_eq!(
        lua.load_named("bad\0name", "").unwrap_err().kind(),
        ErrorKind::Conversion
    );
    lua.exec("answer = 42")?;
    assert_eq!(lua.get_global::<i32>("answer")?, 42);
    Ok(())
}

#[test]
fn conversions_are_checked() -> Result<()> {
    let mut lua = Lua::with_libraries(Libraries::BASE | Libraries::STRING)?;
    assert!(lua.eval::<bool>("return io==nil and package==nil and type(string)=='table'")?);
    let binary = LuaBytes(vec![0, 128, 255, 0, 65]);
    assert_eq!(lua.eval_with::<LuaBytes>("return ...", &binary)?, binary);
    let f = lua.load("return ...")?;
    assert_eq!(
        f.call::<String>(&mut lua, binary).unwrap_err().kind(),
        ErrorKind::Conversion
    );
    assert_eq!(
        f.call::<u8>(&mut lua, 256).unwrap_err().kind(),
        ErrorKind::Conversion
    );
    for bad in [
        Value::Number(1.25),
        Value::Number(f64::NAN),
        Value::Number(f64::INFINITY),
        Value::Number(9223372036854775808.),
    ] {
        assert_eq!(
            f.call::<i64>(&mut lua, bad).unwrap_err().kind(),
            ErrorKind::Conversion
        );
    }
    assert!(f.call::<i64>(&mut lua, u64::MAX).is_err());
    assert!(f.call::<i64>(&mut lua, "2").is_err());
    assert_eq!(f.call::<i64>(&mut lua, i64::MIN)?, i64::MIN);
    assert_eq!(f.call::<i64>(&mut lua, 42.0)?, 42);
    let mut bare = Lua::with_libraries(Libraries::NONE)?;
    assert!(bare.eval::<bool>("return _G==nil and math==nil")?);
    assert_eq!(bare.eval::<i32>("return 2+3")?, 5);
    Ok(())
}

#[test]
fn handles_are_scoped_to_their_owner() -> Result<()> {
    let mut a = Lua::new()?;
    let mut b = Lua::new()?;
    let t = a.create_table()?;
    t.raw_set(&mut a, "x", 42)?;
    let weak = t.downgrade();
    let f: LuaFunction = a.eval("return function(t) return t.x end")?;
    for mode in ["generational", "incremental"] {
        a.eval_with::<()>("collectgarbage(...)", mode)?;
        for _ in 0..3 {
            a.collect_garbage();
        }
        assert_eq!(f.call::<i64>(&mut a, &t)?, 42);
        assert!(t.same(&mut a, &weak.upgrade().unwrap())?);
        assert_eq!(
            f.call::<()>(&mut b, ()).unwrap_err().kind(),
            ErrorKind::ForeignVm
        );
        assert_eq!(
            b.set_global("bad", &t).unwrap_err().kind(),
            ErrorKind::ForeignVm
        );
    }
    a.set_global("still_live", &t)?;
    drop(t);
    assert!(weak.upgrade().is_none());
    let new: LuaTable = a.get_global("still_live")?;
    assert_eq!(new.raw_get::<i32>(&mut a, "x")?, 42);
    let weak = new.downgrade();
    drop(a);
    assert!(weak.upgrade().is_none());
    assert_eq!(new.raw_len(&mut b).unwrap_err().kind(), ErrorKind::Expired);
    Ok(())
}

#[test]
fn tables_protect_metamethods_and_retain_nonstring_errors() -> Result<()> {
    let mut lua = Lua::new()?;
    let t:LuaTable=lua.eval("return setmetatable({}, {__index=function(t,k) collectgarbage(); if k=='bad' then error(t) end return 42 end, __newindex=function(t,k,v) rawset(t,k,v+1) end})")?;
    assert_eq!(t.get::<u8>(&mut lua, "answer")?, 42);
    assert!(t.raw_get::<Option<u8>>(&mut lua, "answer")?.is_none());
    assert!(t.is_empty(&mut lua)?);
    t.set(&mut lua, "v", 7)?;
    assert_eq!(t.raw_get::<i32>(&mut lua, "v")?, 8);
    let e = t.get::<Value>(&mut lua, "bad").unwrap_err();
    let Some(Value::Table(object)) = e.object() else {
        panic!("{e:?}")
    };
    assert!(object.same(&mut lua, &t)?);
    for k in [Value::Nil, Value::Number(f64::NAN)] {
        assert_eq!(
            t.raw_set(&mut lua, k, 1).unwrap_err().kind(),
            ErrorKind::Runtime
        );
    }
    let snapshot = t.pairs(&mut lua)?;
    t.raw_set(&mut lua, "v", Value::Nil)?;
    assert!(t.is_empty(&mut lua)?);
    assert_eq!(snapshot.len(), 1);
    assert_eq!(lua.eval::<u8>("return 123")?, 123);
    Ok(())
}

#[test]
fn raw_len_shares_the_lua_border_hint_and_ignores_len_metamethods() -> Result<()> {
    let mut lua = Lua::new()?;
    let t: LuaTable = lua.eval("return {nil,2,nil,4,nil,6}")?;
    assert_eq!(t.raw_len(&mut lua)?, 2);
    t.raw_set(&mut lua, 3, true)?;
    assert_eq!(lua.eval_with::<i64>("return #(...)", &t)?, 4);
    t.raw_set(&mut lua, 2, None::<i64>)?;
    lua.collect_garbage();
    assert_eq!(t.raw_len(&mut lua)?, 4);
    let n: i64 = lua.eval_with(
        "local t=...; setmetatable(t,{__len=function() return 99 end}); return #t",
        &t,
    )?;
    assert_eq!(n, 99);
    assert_eq!(t.raw_len(&mut lua)?, 4);
    assert_eq!(lua.eval_with::<i64>("return rawlen(...)", &t)?, 4);
    Ok(())
}

#[test]
fn collections_are_dense_and_acyclic() -> Result<()> {
    let mut lua = Lua::new()?;
    let f = lua.load("return ...")?;
    let data = HashMap::from([("a".to_owned(), vec![1, 2, 3]), ("b".to_owned(), vec![])]);
    assert_eq!(
        f.call::<HashMap<String, Vec<i32>>>(&mut lua, data.clone())?,
        data
    );
    assert!(f.call::<()>(&mut lua, vec![Some(1), None]).is_err());
    for src in [
        "return {[2]=4}",
        "return {1,k=2}",
        "return {[math.maxinteger]=1}",
    ] {
        assert_eq!(
            lua.eval::<Vec<i32>>(src).unwrap_err().kind(),
            ErrorKind::Conversion
        );
    }
    let e = lua
        .eval::<Vec<Vec<i32>>>("local a={};a[1]=a;return a")
        .unwrap_err();
    assert!(e.message().contains("cycle"));
    assert_eq!(
        lua.eval::<Vec<Vec<i32>>>("local a={1}; return {a,a}")?,
        [vec![1], vec![1]]
    );
    Ok(())
}

#[test]
fn allocator_failure_is_caught_and_reusable() -> Result<()> {
    for bytes in [0, 32, 512, 4096, 8192] {
        if let Err(e) = Lua::with_options(Libraries::ALL, Some(bytes)) {
            assert_eq!(e.kind(), ErrorKind::Memory);
        }
    }
    let mut lua = Lua::new()?;
    let f = lua.load("return string.rep('z',200000)")?;
    let limit = lua.used_memory();
    lua.set_memory_limit(Some(limit));
    assert_eq!(
        f.call::<String>(&mut lua, ()).unwrap_err().kind(),
        ErrorKind::Memory
    );
    assert_eq!(lua.set_memory_limit(None), Some(limit));
    assert_eq!(f.call::<String>(&mut lua, ())?.len(), 200000);
    Ok(())
}

#[test]
fn module_cache_and_loader_configuration_are_state_local() -> Result<()> {
    let mut first = Lua::new()?;
    let mut second = Lua::new()?;
    first.eval::<()>(
        r#"
        package.preload.local_probe = function() return 42 end
        assert(require('local_probe') == 42)
        package.searchers = {}
        package.loadlib = nil
        "#,
    )?;
    second.eval_with::<()>(
        r#"
        assert(package.loaded.local_probe == nil and package.preload.local_probe == nil)
        if ... then
            assert(type(package.loadlib) == 'function' and #package.searchers == 4)
        else
            assert(package.loadlib == nil and #package.searchers == 2)
        end
        package.preload.local_probe = function() return 99 end
        assert(require('local_probe') == 99)
        "#,
        cfg!(feature = "c-api"),
    )?;
    drop(second);
    first.eval::<()>("assert(require('local_probe') == 42)")
}
