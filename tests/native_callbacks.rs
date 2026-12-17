#![cfg(feature = "rust-api")]
use rs_lua::rust_api::*;
use std::cell::Cell;
use std::rc::Rc;

fn add(a: i64, b: i64) -> i64 {
    a.wrapping_add(b)
}

#[test]
fn module_registration_and_require_cache() -> Result<()> {
    let mut lua = Lua::new()?;
    lua.module("mymath")?
        .function("add", add)?
        .function("minmax", |a: i64, b: i64| (a.min(b), a.max(b)))?
        .function("answer", || 42)?
        .function(
            "check",
            |v: i64| if v >= 0 { Ok(v) } else { Err("negative") },
        )?
        .constant("PI", std::f64::consts::PI)?
        .register()?;
    lua.exec(r#"
        assert(package.loaded.mymath == nil and type(package.preload.mymath)=='function')
        local m = require('mymath')
        assert(m == require('mymath') and m.add(20,22)==42 and m.answer()==42)
        assert(m.add(math.maxinteger,1)==math.mininteger and m.PI == math.pi)
        local a,b=m.minmax(30,10); assert(a==10 and b==30)
        local ok,e = pcall(m.add, 5, "10")
        assert(not ok and e:match('mymath.add') and e:match('#2') and e:match('integer') and e:match('string'), e)
        ok,e = pcall(m.check,-1); assert(not ok and e:match('mymath.check') and e:match('negative'),e)
        package.loaded.mymath=nil
        m.PI = nil
        local n=require('mymath')
        assert(m~=n and n.PI == math.pi)
    "#)?;
    assert_eq!(
        lua.module("mymath")?.register().unwrap_err().kind(),
        ErrorKind::Duplicate
    );
    assert_eq!(
        lua.module("math")?.register().unwrap_err().kind(),
        ErrorKind::Duplicate
    );
    assert!(lua.module("a\0b").is_err());
    assert!(
        lua.module("bad")?
            .constant("f", 1)?
            .function("f", add)
            .is_err()
    );
    assert!(lua.module("bad")?.constant("n", Value::Nil).is_err());
    assert!(lua.eval::<bool>("return package.preload.bad==nil and package.loaded.bad==nil")?);
    let mut bare = Lua::with_libraries(Libraries::BASE)?;
    assert_eq!(
        bare.module("m")?.register().unwrap_err().kind(),
        ErrorKind::MissingLibrary
    );
    let t = bare.module("m")?.function("add", add)?.build()?;
    assert_eq!(
        t.get::<LuaFunction>(&mut bare, "add")?
            .call::<i64>(&mut bare, (6, 7))?,
        13
    );
    assert_eq!(
        lua.module("x")?
            .constant("foreign", t)
            .err()
            .unwrap()
            .kind(),
        ErrorKind::ForeignVm
    );
    lua.exec("package.preload={} ")?;
    assert_eq!(
        lua.module("x")?.register().unwrap_err().kind(),
        ErrorKind::MissingLibrary
    );
    Ok(())
}

#[test]
fn callbacks_preserve_frames_and_reentry() -> Result<()> {
    let mut lua = Lua::new()?;
    let mut n = 0;
    let counter = lua.create_function_mut(move |cx, recursive: bool| {
        n += 1;
        if recursive {
            cx.exec("counter(false)")?;
        }
        Ok(n)
    })?;
    lua.set_global("counter", counter)?;
    let outer = lua.create_function(|cx, (f, x): (LuaFunction, i64)| {
        cx.collect_garbage();
        let y = f.call::<i64>(cx, x)?;
        Ok((x, y))
    })?;
    lua.set_global("outer", outer)?;
    lua.exec(
        r#"
        assert(counter(false)==1)
        local ok,e=pcall(counter,true)
        assert(not ok and e:match('already running'),e)
        assert(counter(false)==3)
        local function tail(...) return outer(...) end
        local function twice(n) return n*2 end
        local n=0
        debug.sethook(function(ev)
            if debug.getinfo(2,'f').func==outer then n=n+1 end
        end, 'cr')
        local a,b=tail(twice,21)
        debug.sethook()
        assert(a==21 and b==42 and n==2,n)
        local info=debug.getinfo(outer,'Su')
        assert(info.what=='C' and info.nups==0)
        assert(debug.getupvalue(outer,1)==nil)
        assert(debug.setupvalue(outer,1,1)==nil)
        local err={}
        local ok,x=pcall(outer,function() error(err) end,1)
        assert(not ok and x==err)
        local count=0
        ok,x=xpcall(outer,function(v) count=count+1; return v end,function() error(err) end,2)
        assert(not ok and x==err and count==1)
        local co=coroutine.create(function() return outer(coroutine.yield,5) end)
        ok,x=coroutine.resume(co)
        assert(not ok and tostring(x):match('yield'), tostring(x))
    "#,
    )?;
    assert_eq!(lua.eval::<i32>("return counter(false)")?, 4);
    Ok(())
}

#[test]
fn raw_views_survive_reallocation_and_discard_partial_output() -> Result<()> {
    let mut lua = Lua::new()?;
    let raw = lua.create_raw_function(|args, out| {
        assert!(args.get::<i64>(0).is_err());
        let n = args.get::<usize>(1)?;
        if n == 0 {
            out.push(100)?;
            return Err(Error::runtime("partial failure"));
        }
        for _ in 0..n {
            out.push(args.get::<i64>(2)?)?;
        }
        args.context().collect_garbage();
        assert_eq!(args.len(), 2);
        out.push(args.get::<i64>(2)?)
    })?;
    lua.set_global("raw", raw)?;
    lua.exec(
        r#"
        local ok,e=pcall(raw,0,9)
        assert(not ok and e=='partial failure',tostring(e))
        local values = table.pack(raw(4095, 77))
        assert(values.n == 4096 and values[1]==77 and values[4096]==77)
    "#,
    )?;
    Ok(())
}

struct Token(Rc<Cell<usize>>);
impl Drop for Token {
    fn drop(&mut self) {
        self.0.set(self.0.get() + 1);
    }
}

#[test]
fn closure_capture_survives_gc_and_drops_once() -> Result<()> {
    let drops = Rc::new(Cell::new(0));
    let mut lua = Lua::new()?;
    let c = Token(drops.clone());
    let f = lua.create_function(move |_, ()| {
        let _ = &c;
        Ok(4)
    })?;
    lua.set_global("held", &f)?;
    drop(f);
    for mode in ["generational", "incremental"] {
        lua.eval_with::<()>(
            "collectgarbage(...); collectgarbage(); assert(held()==4)",
            mode,
        )?;
    }
    assert_eq!(drops.get(), 0);
    lua.set_global("held", Value::Nil)?;
    lua.collect_garbage();
    lua.collect_garbage();
    assert_eq!(drops.get(), 1);
    let c = Token(drops.clone());
    let f = lua.create_function(move |_, ()| {
        let _ = &c;
        Ok(2)
    })?;
    drop(lua);
    assert_eq!(drops.get(), 2);
    assert!(f.downgrade().upgrade().is_none());
    Ok(())
}

#[test]
fn denied_registration_and_result_are_recoverable() -> Result<()> {
    let mut lua = Lua::new()?;
    let f = lua.create_function(|_, ()| Ok("x".repeat(100_000)))?;
    lua.collect_garbage();
    lua.set_memory_limit(Some(1));
    assert!(lua.module("failed")?.function("add", add).is_err());
    assert_eq!(
        f.call::<String>(&mut lua, ()).unwrap_err().kind(),
        ErrorKind::Memory
    );
    lua.set_memory_limit(None);
    assert_eq!(f.call::<String>(&mut lua, ())?.len(), 100_000);
    lua.exec("assert(package.loaded.failed==nil and package.preload.failed==nil)")?;
    Ok(())
}

#[cfg(panic = "unwind")]
#[test]
fn panic_does_not_escape_callback_or_lease() -> Result<()> {
    let mut lua = Lua::new()?;
    let f = lua.create_function_mut(|_, bad: bool| {
        if bad {
            panic!("private diagnostic")
        }
        Ok(42)
    })?;
    let error = f.call::<i64>(&mut lua, true).unwrap_err();
    assert_eq!(error.message(), "panic in Rust callback");
    assert_eq!(f.call::<i64>(&mut lua, false)?, 42);
    Ok(())
}

#[test]
fn failed_publication_never_leaves_a_partial_module() -> Result<()> {
    let mut failures = 0;
    let mut successes = 0;
    for extra in (0..=1024).step_by(16) {
        let mut lua = Lua::new()?;
        lua.collect_garbage();
        lua.set_memory_limit(Some(lua.used_memory() + extra));
        let result = lua
            .module("fresh.module")?
            .function("add", add)
            .and_then(|m| m.constant("factor", 2))
            .and_then(Module::register);
        lua.set_memory_limit(None);
        if let Err(err) = result {
            failures += 1;
            assert_eq!(err.kind(), ErrorKind::Memory);
            lua.exec("assert(package.preload['fresh.module']==nil and package.loaded['fresh.module']==nil)")?;
            lua.module("fresh.module")?
                .function("add", add)?
                .register()?;
        } else {
            successes += 1;
            lua.exec("assert(require('fresh.module').factor==2)")?;
        }
        lua.exec("assert(require('fresh.module').add(20,22)==42)")?;
    }
    assert!(failures > 0 && successes > 0, "{failures}/{successes}");
    Ok(())
}

#[test]
fn foreign_error_object_is_not_reported_as_allocator_failure() -> Result<()> {
    let mut a = Lua::new()?;
    let mut b = Lua::new()?;
    let foreign = a.exec("error({})").unwrap_err();
    let f = b.create_function(move |_, ()| -> Result<()> { Err(foreign.clone()) })?;
    let err = f.call::<()>(&mut b, ()).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Runtime);
    assert!(err.message().contains("different Lua VM"));
    drop(a);
    assert!(
        f.call::<()>(&mut b, ())
            .unwrap_err()
            .message()
            .contains("expired")
    );
    Ok(())
}

#[test]
fn counted_loop_reloads_native_closure_and_honors_late_yield() -> Result<()> {
    let mut lua = Lua::new()?;
    let next = lua.create_resumable(|cx, i: i64| {
        cx.collect_garbage();
        if i == 7 {
            return Ok(Step::yield_with(i, |_, n: i64| Ok(Step::done(n))));
        }
        Ok(Step::done(i + 10))
    })?;
    let first = lua.create_function(move |cx, i: i64| {
        if i == 4 {
            cx.set_global("active", next.clone())?;
            cx.collect_garbage();
        }
        Ok(i)
    })?;
    lua.set_global("active", first)?;
    lua.exec(
        r#"
        local thread = coroutine.create(function()
            local sum = 0
            for i = 1, 9 do sum = sum + active(i) + 1 end
            return sum
        end)
        local ok, n = coroutine.resume(thread)
        assert(ok and n == 7)
        collectgarbage()
        ok, n = coroutine.resume(thread, 107)
        assert(ok and n == 194, n)
        assert(coroutine.status(thread) == 'dead')
        "#,
    )?;
    Ok(())
}
