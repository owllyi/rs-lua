#![cfg(feature = "rust-api")]
use rs_lua::rust_api::*;
use std::{cell::Cell, rc::Rc};

struct Ticket(Rc<Cell<usize>>);
impl Drop for Ticket {
    fn drop(&mut self) {
        self.0.set(self.0.get() + 1);
    }
}

#[test]
fn interleave_rust_lua_and_two_instances() -> Result<()> {
    let mut lua = Lua::new()?;
    let ask = lua.create_resumable(|cx, (n, t): (i64, LuaTable)| {
        assert_eq!(cx.current_thread().status(cx)?, ThreadStatus::Running);
        Ok(Step::yield_with((n, None::<i64>), move |cx, x: i64| {
            assert_eq!(cx.current_thread().status(cx)?, ThreadStatus::Running);
            cx.collect_garbage();
            let delta = t.get::<i64>(cx, "delta")?;
            Ok(Step::yield_with(
                (n + x, Some(delta)),
                move |_, y: String| Ok(Step::done((n + x + delta, y))),
            ))
        }))
    })?;
    let a = ask.thread(&mut lua)?;
    let b = ask.thread(&mut lua)?;
    for (thread, n) in [(&a, 10), (&b, 20)] {
        let payload = lua.create_table()?;
        payload.set(&mut lua, "delta", n + 1)?;
        assert_eq!(
            thread.resume::<(i64, Option<i64>)>(&mut lua, (n, payload))?,
            Resume::Yielded((n, None))
        );
        lua.collect_garbage();
    }
    lua.eval_with::<()>(
        r#"
        local a, b = ...
        local ok, x, y = coroutine.resume(b, 5)
        assert(ok and x == 25 and y == 21)
        collectgarbage()
        ok, x, y = coroutine.resume(a, 2)
        assert(ok and x == 12 and y == 11)
        "#,
        (&a, &b),
    )?;
    assert_eq!(
        a.resume::<(i64, String)>(&mut lua, "first")?,
        Resume::Returned((23, "first".into()))
    );
    assert_eq!(
        b.resume::<(i64, String)>(&mut lua, "second")?,
        Resume::Returned((46, "second".into()))
    );
    Ok(())
}

#[test]
fn cancel_gc_and_vm_drop_each_release_once() -> Result<()> {
    for mode in ["incremental", "generational"] {
        let mut lua = Lua::new()?;
        lua.eval_with::<()>("collectgarbage(...); closed=0", mode)?;
        let drops = Rc::new(Cell::new(0));
        let count = drops.clone();
        let ask = lua.create_resumable(move |_, ()| {
            let guard = Ticket(count.clone());
            Ok(Step::yield_with(9, move |_, ()| {
                drop(guard);
                Ok(Step::done(77))
            }))
        })?;
        let wrapper = lua.load(
            r#"
            local ask = ...
            local slot <close> = setmetatable({}, {__close=function() closed=closed+1 end})
            return ask()
        "#,
        )?;
        for i in 1..=3 {
            let t = wrapper.thread(&mut lua)?;
            assert_eq!(t.resume::<i64>(&mut lua, &ask)?, Resume::Yielded(9));
            assert_eq!(drops.get(), i - 1);
            match i {
                1 => {
                    t.cancel(&mut lua)?;
                    t.close(&mut lua)?;
                }
                2 => assert_eq!(t.resume::<i64>(&mut lua, ())?, Resume::Returned(77)),
                _ => {
                    drop(t);
                    for _ in 0..3 {
                        lua.collect_garbage();
                    }
                }
            }
            assert_eq!(drops.get(), i);
        }
        assert_eq!(lua.get_global::<usize>("closed")?, 2);
        let t = ask.thread(&mut lua)?;
        assert_eq!(t.resume::<i64>(&mut lua, ())?, Resume::Yielded(9));
        drop(lua);
        assert_eq!(drops.get(), 4);
        drop(t);
        assert_eq!(drops.get(), 4);
    }
    Ok(())
}

fn sequence(n: i64) -> Step<i64> {
    if n == 0 {
        return Step::done(0);
    }
    Step::yield_with(n, move |_, input: i64| {
        assert_eq!(input, n);
        Ok(sequence(n - 1))
    })
}

#[test]
fn long_chain_has_bounded_stack_and_balanced_hooks() -> Result<()> {
    let mut lua = Lua::new()?;
    let f = lua.create_resumable(|_, n: i64| Ok(sequence(n)))?;
    let task = f.thread(&mut lua)?;
    lua.eval_with::<()>(
        r#"
        local task, f = ...
        calls, returns = 0, 0
        debug.sethook(task, function(event)
            if debug.getinfo(2, 'f').func == f then
                if event == 'call' then calls = calls + 1 end
                if event == 'return' then returns = returns + 1 end
            end
        end, "cr")
    "#,
        (&task, &f),
    )?;
    assert_eq!(task.resume::<i64>(&mut lua, 20000)?, Resume::Yielded(20000));
    lua.collect_garbage();
    let used = lua.used_memory();
    for n in (2..=20000).rev() {
        assert_eq!(
            task.resume::<i64>(&mut lua, n)?,
            Resume::Yielded(n as i64 - 1)
        );
    }
    lua.collect_garbage();
    assert!(lua.used_memory() <= used + 2048);
    assert_eq!(task.resume::<i64>(&mut lua, 1)?, Resume::Returned(0));
    assert_eq!(lua.eval::<(i64, i64)>("return calls, returns")?, (1, 1));
    Ok(())
}

#[test]
fn only_the_owning_activation_may_suspend() -> Result<()> {
    let mut lua = Lua::new()?;
    let drops = Rc::new(Cell::new(0));
    let count = drops.clone();
    let f = lua.create_resumable(move |_, n: i64| {
        if n == 0 {
            return Ok(Step::done(0));
        }
        let held = Ticket(count.clone());
        Ok(Step::yield_with(n, move |cx, (): ()| {
            drop(held);
            cx.exec("assert(not pcall(coroutine.close,coroutine.running()))")?;
            Ok(Step::done(n))
        }))
    })?;
    assert_eq!(f.call::<i64>(&mut lua, 0)?, 0);
    let error = f.call::<i64>(&mut lua, 1).unwrap_err();
    assert!(error.message().contains("outside a coroutine"), "{error:?}");
    assert_eq!(drops.get(), 1);
    let nested = f.clone();
    let wrapper = lua.create_function(move |cx, (): ()| {
        let e = nested.call::<()>(cx, 2).unwrap_err();
        assert!(e.message().contains("C-call boundary"), "{e:?}");
        Ok(45)
    })?;
    let t = wrapper.thread(&mut lua)?;
    assert_eq!(t.resume::<i64>(&mut lua, ())?, Resume::Returned(45));
    assert_eq!(drops.get(), 2);
    let t = f.thread(&mut lua)?;
    assert_eq!(t.resume::<i64>(&mut lua, 5)?, Resume::Yielded(5));
    assert_eq!(t.resume::<i64>(&mut lua, ())?, Resume::Returned(5));
    assert_eq!(drops.get(), 3);
    Ok(())
}

#[test]
fn module_can_yield_no_values_and_propagate_original_error() -> Result<()> {
    let mut lua = Lua::new()?;
    lua.module("requests")?
        .resumable_function("fetch", |_, token: LuaTable| {
            Ok(Step::yield_with((), move |cx, input: MultiValue| {
                if input.0.is_empty() {
                    cx.eval_with::<()>("error(...)", &token)?;
                }
                Ok(Step::done(input))
            }))
        })?
        .register()?;
    lua.exec(
        r#"
        local requests = require("requests")
        local token = {}
        local function run() return pcall(requests.fetch, token) end
        local a,b = coroutine.create(run),coroutine.create(run)
        for _,t in ipairs{a,b} do
            local r = table.pack(coroutine.resume(t))
            assert(r.n == 1 and r[1])
        end
        collectgarbage()
        local r = table.pack(coroutine.resume(a))
        assert(r.n == 3 and r[1] and not r[2] and r[3] == token)
        r = table.pack(coroutine.resume(b,nil,123,nil))
        assert(r.n == 5 and r[1] and r[2] and r[3] == nil and r[4] == 123 and r[5] == nil)
    "#,
    )?;
    Ok(())
}

#[test]
fn bad_resume_input_and_oom_do_not_retain_state() -> Result<()> {
    let mut lua = Lua::new()?;
    let drops = Rc::new(Cell::new(0));
    let count = drops.clone();
    let f = lua.create_resumable(move |_, (): ()| {
        let held = Ticket(count.clone());
        Ok(Step::yield_with("ready", move |_, n: u8| {
            drop(held);
            Ok(Step::done((n, "a".repeat(100_000))))
        }))
    })?;
    for i in 0..3 {
        let t = f.thread(&mut lua)?;
        assert_eq!(
            t.resume::<String>(&mut lua, ())?,
            Resume::Yielded("ready".into())
        );
        if i == 0 {
            let err = t.resume::<()>(&mut lua, "not an integer").unwrap_err();
            assert_eq!(err.kind(), ErrorKind::Runtime);
        } else if i == 1 {
            lua.set_memory_limit(Some(1));
            let err = t.resume::<()>(&mut lua, 7).unwrap_err();
            lua.set_memory_limit(None);
            assert_eq!(err.kind(), ErrorKind::Memory);
        } else {
            let Resume::Returned((n, text)) = t.resume::<(u8, String)>(&mut lua, 7)? else {
                panic!()
            };
            assert_eq!((n, text.len()), (7, 100_000));
        }
        assert_eq!(drops.get(), i + 1);
        if i < 2 {
            assert_eq!(t.status(&mut lua)?, ThreadStatus::Error);
            assert!(t.close(&mut lua).is_err());
        }
        t.close(&mut lua)?;
        lua.collect_garbage();
        assert_eq!(drops.get(), i + 1);
    }
    assert_eq!(lua.eval::<i64>("return 21*2")?, 42);
    Ok(())
}

#[test]
fn foreign_values_cannot_leak_across_resume() -> Result<()> {
    let mut a = Lua::new()?;
    let mut b = Lua::new()?;
    let other = b.create_table()?;
    let f = a.create_resumable(move |_, (): ()| {
        let other = other.clone();
        Ok(Step::yield_with((), move |_, (): ()| {
            Ok(Step::done((7, other)))
        }))
    })?;
    let t = f.thread(&mut a)?;
    assert_eq!(t.resume::<()>(&mut a, ())?, Resume::Yielded(()));
    assert_eq!(
        t.resume::<()>(&mut b, ()).unwrap_err().kind(),
        ErrorKind::ForeignVm
    );
    let err = t.resume::<()>(&mut a, ()).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Runtime);
    assert!(matches!(err.object(), Some(Value::String(_))));
    assert_eq!(a.eval::<i64>("return 7")?, 7);
    Ok(())
}

#[cfg(panic = "unwind")]
#[test]
fn panic_in_resume_or_cancel_does_not_escape() -> Result<()> {
    struct BadDrop;
    impl Drop for BadDrop {
        fn drop(&mut self) {
            panic!("private destructor diagnostic")
        }
    }
    let mut lua = Lua::new()?;
    let f = lua.create_resumable(|_, (): ()| {
        let held = BadDrop;
        Ok(Step::<()>::yield_with((), move |_, (): ()| {
            drop(held);
            Ok(Step::done(()))
        }))
    })?;
    for how in 0..3 {
        let t = f.thread(&mut lua)?;
        assert_eq!(t.resume::<()>(&mut lua, ())?, Resume::Yielded(()));
        match how {
            0 => t.cancel(&mut lua)?,
            1 => assert_eq!(
                t.resume::<()>(&mut lua, ()).unwrap_err().message(),
                "panic in Rust callback"
            ),
            _ => drop(t),
        }
        lua.collect_garbage();
        assert_eq!(lua.eval::<i64>("return 9")?, 9);
    }
    Ok(())
}

#[test]
fn repeating_steps_keep_independent_state_until_return_cancel_or_error() -> Result<()> {
    let mut lua = Lua::new()?;
    let drops = Rc::new(Cell::new(0));
    let count = drops.clone();
    let f = lua.create_resumable(move |_, mut n: i64| {
        let held = Ticket(count.clone());
        Ok(Step::yield_with_mut(n, move |cx, delta: i64| {
            let _held = &held;
            if delta < 0 {
                return Err(Error::runtime("bad step"));
            }
            if delta == 0 {
                return Ok(Resume::Returned((n, true)));
            }
            let current = cx.current_thread();
            assert_eq!(
                current.resume::<()>(cx, ()).unwrap_err().kind(),
                ErrorKind::Busy
            );
            n += delta;
            Ok(Resume::Yielded(n))
        }))
    })?;
    let a = f.thread(&mut lua)?;
    let b = f.thread(&mut lua)?;
    let c = f.thread(&mut lua)?;
    for (t, n) in [(&a, 10), (&b, 20), (&c, 30)] {
        assert_eq!(t.resume::<i64>(&mut lua, n)?, Resume::Yielded(n));
    }
    for i in 1..=1500 {
        if i % 200 == 0 {
            lua.collect_garbage();
        }
        for (t, n, delta) in [(&a, 10, 1), (&b, 20, 2), (&c, 30, 3)] {
            assert_eq!(
                t.resume::<i64>(&mut lua, delta)?,
                Resume::Yielded(n + i * delta)
            );
        }
    }
    assert_eq!(drops.get(), 0);
    b.cancel(&mut lua)?;
    assert_eq!(drops.get(), 1);
    assert_eq!(
        c.resume::<()>(&mut lua, -1).unwrap_err().message(),
        "bad step"
    );
    assert_eq!(drops.get(), 2);
    assert_eq!(
        a.resume::<(i64, bool)>(&mut lua, 0)?,
        Resume::Returned((1510, true))
    );
    assert_eq!(drops.get(), 3);
    drop(lua);
    assert_eq!(drops.get(), 3);
    Ok(())
}
