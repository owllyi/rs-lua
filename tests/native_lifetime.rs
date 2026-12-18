#![cfg(feature = "rust-api")]
use rs_lua::rust_api::*;
use std::{cell::Cell, rc::Rc};

struct CountDrop(Rc<Cell<usize>>);
impl Drop for CountDrop {
    fn drop(&mut self) {
        self.0.set(self.0.get() + 1);
    }
}

#[test]
fn weak_tokens_track_clones_not_lua_identity() -> Result<()> {
    let mut lua = Lua::new()?;
    let drops = Rc::new(Cell::new(0));
    let value = lua.create_userdata(CountDrop(drops.clone()))?;
    lua.set_global("kept", &value)?;
    let independent: LuaUserData = lua.get_global("kept")?;
    assert!(independent.same(&mut lua, &value)?);
    let clone = value.clone();
    let weak = value.downgrade();
    drop(value);
    lua.collect_garbage();
    assert!(weak.upgrade().unwrap().same(&mut lua, &independent)?);
    drop(clone);
    assert!(weak.upgrade().is_none());
    for _ in 0..64 {
        let replacement: LuaUserData = lua.get_global("kept")?;
        assert!(replacement.same(&mut lua, &independent)?);
        assert!(weak.upgrade().is_none());
    }
    lua.exec("kept = nil")?;
    lua.collect_garbage();
    assert_eq!(drops.get(), 0);
    let other = independent.downgrade();
    drop(lua);
    assert!(other.upgrade().is_none());
    assert_eq!(drops.get(), 1);
    drop(independent);
    assert_eq!(drops.get(), 1);
    Ok(())
}

#[test]
fn finalizer_reenters_rust_and_releases_weak_cycle() -> Result<()> {
    for mode in ["incremental", "generational"] {
        let mut lua = Lua::new()?;
        lua.eval_with::<()>("collectgarbage(...); collectgarbage('stop')", mode)?;
        let calls = Rc::new(Cell::new(0));
        let drops = Rc::new(Cell::new(0));
        let payload_drops = Rc::new(Cell::new(0));
        let payload = lua.create_userdata(CountDrop(payload_drops.clone()))?;
        let payload_handle = payload.downgrade();
        let owner = lua.create_table()?;
        let weak = owner.downgrade();
        let counter = calls.clone();
        let stamp = CountDrop(drops.clone());
        let callback = lua.create_function(move |cx, f: LuaFunction| {
            let _keep = &stamp;
            payload.with::<CountDrop, _>(cx, |p| assert_eq!(p.0.get(), 0))?;
            counter.set(counter.get() + 1);
            assert!(weak.upgrade().is_none());
            let err = f.call::<()>(cx, ()).unwrap_err();
            assert!(matches!(err.object(), Some(Value::Table(_))));
            cx.eval::<i64>("return 6*7")
        })?;
        let observer = callback.downgrade();
        owner.raw_set(&mut lua, "callback", callback)?;
        lua.eval_with::<()>(
            r#"
            local t = ...
            setmetatable(t, {__gc=function(self)
                answer = self.callback(function() error(self) end)
            end})
        "#,
            owner,
        )?;
        assert!(observer.upgrade().is_none());
        assert_eq!(calls.get(), 0);
        assert!(payload_handle.upgrade().is_some());
        lua.collect_garbage();
        assert_eq!(calls.get(), 1);
        assert_eq!(lua.get_global::<i64>("answer")?, 42);
        for _ in 0..3 {
            lua.collect_garbage();
        }
        assert_eq!(drops.get(), 1);
        assert!(payload_handle.upgrade().is_none());
        assert_eq!(payload_drops.get(), 1);
        drop(lua);
        assert_eq!((calls.get(), drops.get(), payload_drops.get()), (1, 1, 1));
    }
    Ok(())
}

#[test]
fn nested_resume_separates_child_error_and_close_error() -> Result<()> {
    let mut lua = Lua::new()?;
    let drive = lua.create_function(
        |cx, (child, first, second): (LuaThread, LuaTable, LuaTable)| {
            let parent = cx.current_thread();
            let error = child.resume::<()>(cx, (&first, &second)).unwrap_err();
            assert_eq!(child.status(cx)?, ThreadStatus::Error);
            let close_error = child.cancel(cx).unwrap_err();
            assert_eq!(child.status(cx)?, ThreadStatus::Dead);
            cx.collect_garbage();
            for (err, expected) in [(error, first), (close_error, second)] {
                let Some(Value::Table(actual)) = err.object() else {
                    panic!("{err:?}")
                };
                assert!(actual.same(cx, &expected)?);
            }
            assert!(cx.current_thread().same(cx, &parent)?);
            cx.eval::<i64>("return 21*2")
        },
    )?;
    let worker = lua.load(
        r#"
        local first, second = ...
        local guard <close> = setmetatable({}, {__close=function(_, e)
            assert(e == first)
            error(second)
        end})
        error(first)
    "#,
    )?;
    let parent = lua
        .load(
            r#"
        local drive, worker = ...
        for i=1,3 do
            local ok, result = pcall(drive, coroutine.create(worker), {}, {})
            assert(ok, tostring(result))
            coroutine.yield(result)
        end
        return 99
    "#,
        )?
        .thread(&mut lua)?;
    assert_eq!(
        parent.resume::<i64>(&mut lua, (drive, worker))?,
        Resume::Yielded(42)
    );
    for _ in 0..2 {
        lua.collect_garbage();
        assert_eq!(parent.resume::<i64>(&mut lua, ())?, Resume::Yielded(42));
    }
    assert_eq!(parent.resume::<i64>(&mut lua, ())?, Resume::Returned(99));
    Ok(())
}

#[cfg(feature = "rust-macros")]
#[lua_module(name = "retry.module")]
mod retry {
    #[lua_function]
    fn plus_one(x: i64) -> i64 {
        x + 1
    }
}

#[cfg(feature = "rust-macros")]
#[test]
fn failed_registration_releases_captures_and_allows_macro_retry() -> Result<()> {
    let mut lua = Lua::new()?;
    let drops = Rc::new(Cell::new(0));
    let token = CountDrop(drops.clone());
    let object = lua.create_userdata(CountDrop(drops.clone()))?;
    lua.exec("original = package.preload; package.preload = {}")?;
    let err = lua
        .register_module(|cx| {
            cx.module("retry.module")?
                .constant("object", object)?
                .function_with("read", move |_, ()| {
                    let _keep = &token;
                    Ok(7)
                })?
                .register()
        })
        .unwrap_err();
    assert_eq!(err.kind(), ErrorKind::MissingLibrary);
    let install = lua.create_function(|cx, ()| cx.register_module(retry::module))?;
    lua.eval_with::<()>(
        r#"
        local install = ...
        local name = "retry.module"
        assert(not pcall(install))
        assert(package.preload[name] == nil and original[name] == nil and package.loaded[name] == nil)
        package.preload = original
        install()
        local m = require(name)
        assert(m.plus_one(41) == 42 and m.object == nil and m.read == nil)
    "#,
        install,
    )?;
    for _ in 0..5 {
        lua.collect_garbage();
    }
    assert_eq!(drops.get(), 2);
    drop(lua);
    assert_eq!(drops.get(), 2);
    Ok(())
}

#[test]
fn strong_back_reference_lives_until_detach_or_vm_shutdown() -> Result<()> {
    for detach in [true, false] {
        let mut lua = Lua::new()?;
        let drops = Rc::new(Cell::new(0));
        let stamp = CountDrop(drops.clone());
        let t = lua.create_table()?;
        let observer = t.downgrade();
        let retained = t.clone();
        let callback = lua.create_function(move |_, ()| {
            let _keep = &stamp;
            Ok(retained.clone())
        })?;
        t.raw_set(&mut lua, "callback", callback)?;
        drop(t);
        lua.collect_garbage();
        let recovered = observer.upgrade().unwrap();
        let f: LuaFunction = recovered.raw_get(&mut lua, "callback")?;
        let result = f.call::<LuaTable>(&mut lua, ())?;
        assert!(result.same(&mut lua, &recovered)?);
        if detach {
            recovered.raw_set(&mut lua, "callback", Value::Nil)?;
        }
        drop((recovered, f, result));
        lua.collect_garbage();
        assert_eq!(observer.upgrade().is_none(), detach);
        assert_eq!(drops.get(), usize::from(detach));
        drop(lua);
        assert!(observer.upgrade().is_none());
        assert_eq!(drops.get(), 1);
    }
    Ok(())
}

#[test]
fn error_object_keeps_userdata_alive_until_release_or_shutdown() -> Result<()> {
    for shutdown_first in [false, true] {
        let mut lua = Lua::new()?;
        let drops = Rc::new(Cell::new(0));
        let payload = lua.create_userdata(CountDrop(drops.clone()))?;
        lua.set_global("payload", payload)?;
        let error = lua
            .exec("local e = payload; payload = nil; error(e, 0)")
            .unwrap_err();
        assert!(matches!(error.object(), Some(Value::UserData(_))));
        lua.collect_garbage();
        assert_eq!(drops.get(), 0);
        if shutdown_first {
            drop(lua);
            assert_eq!(drops.get(), 1);
            drop(error);
        } else {
            drop(error);
            lua.collect_garbage();
            lua.collect_garbage();
            assert_eq!(drops.get(), 1);
            drop(lua);
        }
        assert_eq!(drops.get(), 1);
    }
    Ok(())
}
