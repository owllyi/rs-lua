#![cfg(feature = "rust-api")]
use rs_lua::rust_api::*;

#[test]
fn suspend_interleave_gc_and_return() -> Result<()> {
    let mut lua = Lua::new()?;
    let f = lua.load(
        r#"
        local n,tag = ...
        local x,y,z = coroutine.yield(n+1,nil,tag)
        local count=select('#',coroutine.yield(x,y,z))
        return count,n*2
    "#,
    )?;
    for mode in ["incremental", "generational"] {
        lua.eval_with::<()>("collectgarbage(...)", mode)?;
        let a = f.thread(&mut lua)?;
        let b = lua.create_thread(&f)?;
        assert_eq!(a.status(&mut lua)?, ThreadStatus::New);
        for (i, t) in [(2, &a), (8, &b)] {
            assert_eq!(
                t.resume::<(i64, Option<u8>, String)>(&mut lua, (i, mode))?,
                Resume::Yielded((i + 1, None, mode.to_string()))
            );
            assert_eq!(t.status(&mut lua)?, ThreadStatus::Suspended);
        }
        lua.collect_garbage();
        assert_eq!(
            a.resume::<(u8, Option<i64>, u8)>(&mut lua, (1, None::<i64>, 3))?,
            Resume::Yielded((1, None, 3))
        );
        assert_eq!(
            b.resume::<(u8, u8, u8)>(&mut lua, (7, 8, 9))?,
            Resume::Yielded((7, 8, 9))
        );
        for (i, t) in [(2, &a), (8, &b)] {
            assert_eq!(
                t.resume::<(u8, i64)>(&mut lua, (None::<u8>, false))?,
                Resume::Returned((2, 2 * i))
            );
            assert_eq!(t.status(&mut lua)?, ThreadStatus::Dead);
            assert_eq!(
                t.resume::<()>(&mut lua, ()).unwrap_err().kind(),
                ErrorKind::Closed
            );
            t.close(&mut lua)?;
        }
    }
    Ok(())
}

#[test]
fn lua_and_rust_can_take_turns_resuming_one_thread() -> Result<()> {
    let mut lua = Lua::new()?;
    let t: LuaThread = lua
        .eval("return coroutine.create(function() local n=coroutine.yield(41); return n+1 end)")?;
    assert_eq!(t.resume::<i64>(&mut lua, ())?, Resume::Yielded(41));
    let result = lua.eval_with::<(bool, i64)>("return coroutine.resume(...)", (&t, 41))?;
    assert_eq!(result, (true, 42));
    assert_eq!(t.status(&mut lua)?, ThreadStatus::Dead);
    let t = lua
        .load("return coroutine.yield('one')")?
        .thread(&mut lua)?;
    lua.set_global("t", &t)?;
    lua.exec("local ok,s=coroutine.resume(t); assert(ok and s=='one')")?;
    assert_eq!(t.resume::<u8>(&mut lua, 42)?, Resume::Returned(42));
    Ok(())
}

#[test]
fn cancel_runs_closers_and_preserves_failed_objects() -> Result<()> {
    let mut lua = Lua::new()?;
    lua.exec("closed=0; token={}")?;
    let f = lua.load(
        r#"
        local fail,close_fail = ...
        local x <close> = setmetatable({}, {__close=function(_,err)
            closed=closed+1
            if fail then assert(err==token) else assert(err==nil) end
            if close_fail then error(token) end
        end})
        if fail then error(token) end
        coroutine.yield(7)
        error('cancel should skip body')
    "#,
    )?;
    let token: LuaTable = lua.get_global("token")?;
    let verify = |lua: &mut Lua, e: Error| -> Result<()> {
        let Some(Value::Table(t)) = e.object() else {
            panic!("wrong error {e:?}")
        };
        assert!(t.same(lua, &token)?);
        Ok(())
    };
    for (i, (fail, close_fail)) in [(false, false), (false, true), (true, false), (true, true)]
        .into_iter()
        .enumerate()
    {
        let t = f.thread(&mut lua)?;
        let result = t.resume::<i64>(&mut lua, (fail, close_fail));
        if fail {
            verify(&mut lua, result.unwrap_err())?;
            assert_eq!(t.status(&mut lua)?, ThreadStatus::Error);
        } else {
            assert_eq!(result?, Resume::Yielded(7));
        }
        assert_eq!(lua.get_global::<usize>("closed")?, i);
        lua.collect_garbage();
        let closed = t.cancel(&mut lua);
        if fail || close_fail {
            verify(&mut lua, closed.unwrap_err())?;
        } else {
            closed?;
        }
        assert_eq!(t.status(&mut lua)?, ThreadStatus::Dead);
        t.close(&mut lua)?;
        assert_eq!(lua.get_global::<usize>("closed")?, i + 1);
    }
    Ok(())
}

#[test]
fn reentry_rejects_active_threads_and_restores_native_frames() -> Result<()> {
    let mut lua = Lua::new()?;
    let main = lua.current_thread();
    assert_eq!(main.status(&mut lua)?, ThreadStatus::Running);
    assert_eq!(main.close(&mut lua).unwrap_err().kind(), ErrorKind::Busy);
    let check = lua.create_function(move |cx, ()| {
        let current = cx.current_thread();
        assert_eq!(current.status(cx)?, ThreadStatus::Running);
        assert_eq!(main.status(cx)?, ThreadStatus::Normal);
        for t in [&main, &current] {
            assert_eq!(t.resume::<()>(cx, ()).unwrap_err().kind(), ErrorKind::Busy);
            assert_eq!(t.close(cx).unwrap_err().kind(), ErrorKind::Busy);
        }
        let err = cx.exec("coroutine.close(coroutine.running())").unwrap_err();
        assert!(err.message().contains("Rust callback"), "{err:?}");
        let nested = cx
            .load("local x=coroutine.yield(8);return x*2")?
            .thread(cx)?;
        assert_eq!(nested.resume::<u8>(cx, ())?, Resume::Yielded(8));
        assert_eq!(nested.resume::<u8>(cx, 21)?, Resume::Returned(42));
        cx.eval::<i64>("return 20+22")
    })?;
    lua.set_global("check", check)?;
    let t = lua
        .load("local n=check();coroutine.yield(n);return check()")?
        .thread(&mut lua)?;
    assert_eq!(t.resume::<u8>(&mut lua, ())?, Resume::Yielded(42));
    assert_eq!(t.resume::<u8>(&mut lua, ())?, Resume::Returned(42));
    assert_eq!(lua.eval::<u8>("return 8")?, 8);
    Ok(())
}

struct CancelOnConvert(LuaThread);
impl IntoLua for CancelOnConvert {
    fn into_lua(self, cx: &mut Context<'_>) -> Result<Value> {
        self.0.cancel(cx)?;
        Ok(Value::Nil)
    }
}

#[test]
fn argument_reentry_oom_and_result_conversion_are_recoverable() -> Result<()> {
    let mut lua = Lua::new()?;
    let f = lua.load("coroutine.yield('wrong type');return 42")?;
    let t = f.thread(&mut lua)?;
    assert_eq!(
        t.resume::<()>(&mut lua, CancelOnConvert(t.clone()))
            .unwrap_err()
            .kind(),
        ErrorKind::Closed
    );
    let mut other = Lua::new()?;
    assert_eq!(
        t.resume::<()>(&mut other, ()).unwrap_err().kind(),
        ErrorKind::ForeignVm
    );
    assert_eq!(
        f.thread(&mut other).unwrap_err().kind(),
        ErrorKind::ForeignVm
    );
    let t = f.thread(&mut lua)?;
    assert_eq!(
        t.resume::<i64>(&mut lua, ()).unwrap_err().kind(),
        ErrorKind::Conversion
    );
    assert_eq!(t.resume::<i64>(&mut lua, ())?, Resume::Returned(42));
    let t = f.thread(&mut lua)?;
    lua.collect_garbage();
    lua.set_memory_limit(Some(1));
    assert_eq!(f.thread(&mut lua).unwrap_err().kind(), ErrorKind::Memory);
    let args = MultiValue((0..4096).map(Value::Integer).collect());
    assert_eq!(
        t.resume::<()>(&mut lua, args).unwrap_err().kind(),
        ErrorKind::Memory
    );
    lua.set_memory_limit(None);
    assert_eq!(t.status(&mut lua)?, ThreadStatus::New);
    assert_eq!(
        t.resume::<String>(&mut lua, ())?,
        Resume::Yielded("wrong type".into())
    );
    t.close(&mut lua)?;
    Ok(())
}
