#![cfg(feature = "rust-api")]
use rs_lua::rust_api::*;
use std::{cell::Cell, rc::Rc};

struct Player {
    name: String,
    hp: i64,
}
impl Player {
    fn damage(&mut self, n: i64) {
        self.hp = self.hp.saturating_sub(n.max(0)).max(0)
    }
    fn alive(&self) -> bool {
        self.hp > 0
    }
}
fn setup(lua: &mut Lua) -> Result<()> {
    lua.class::<Player>("Player")?
        .constructor(|name: String| Player { name, hp: 100 })?
        .field("name", |p| p.name.clone())?
        .field("hp", |p| p.hp)?
        .method_mut("damage", Player::damage)?
        .method("alive", Player::alive)?
        .method_with("read", |cx, p, f: LuaFunction| f.call::<i64>(cx, p.hp))?
        .method_mut_with("adjust", |cx, p, f: LuaFunction| {
            let new = f.call::<i64>(cx, p.hp)?;
            p.hp = new;
            Ok(new)
        })?
        .register()
}

#[test]
fn typed_class_and_exclusive_borrows() -> Result<()> {
    let mut lua = Lua::new()?;
    setup(&mut lua)?;
    let p: LuaUserData = lua.eval(
        r#"
        local p=Player.new('Louis')
        p:damage(30)
        assert(p.name=='Louis' and p.hp==70 and p:alive())
        assert(type(p)=='userdata' and getmetatable(p)=='Player')
        assert(not pcall(function() p.hp=2 end))
        assert(p.nonexistent==nil and p[1]==nil and p["\255"]==nil)
        assert(p:read(function(x) return x+p.hp end)==140)
        local change=p.damage
        local ok,e=pcall(p.read,p,function() return change(p,4) end)
        assert(not ok and e:match('conflicting'),e)
        ok,e=pcall(p.adjust,p,function() return p.hp end)
        assert(not ok and e:match('conflicting'),e)
        local close=debug.getmetatable(p).__close
        ok,e=pcall(p.adjust,p,function() return close(p) end)
        assert(not ok and e:match('conflicting'),e)
        assert(p:adjust(function(n) collectgarbage(); return n+1 end)==71)
        assert(not pcall(change) and not pcall(change,{},1))
        assert(not pcall(change,p,'1'))
        return p
    "#,
    )?;
    assert!(p.is::<Player>(&mut lua)?);
    assert!(!p.is::<String>(&mut lua)?);
    assert_eq!(p.with::<Player, _>(&mut lua, |p| p.hp)?, 71);
    p.with_mut::<Player, _>(&mut lua, |p| p.damage(71))?;
    assert!(!lua.eval_with::<bool>("return (...):alive()", &p)?);
    assert_eq!(
        p.take::<String>(&mut lua).unwrap_err().kind(),
        ErrorKind::Conversion
    );
    let player = p.take::<Player>(&mut lua)?;
    assert_eq!((player.name, player.hp), ("Louis".into(), 0));
    assert!(p.is_closed(&mut lua)?);
    assert!(!p.close(&mut lua)?);
    assert!(
        lua.eval_with::<i64>("return (...).hp", p)
            .unwrap_err()
            .message()
            .contains("closed")
    );
    Ok(())
}

#[test]
fn class_identity_survives_metatable_transplants() -> Result<()> {
    let mut lua = Lua::new()?;
    setup(&mut lua)?;
    lua.class::<Player>("Second")?
        .constructor(|| Player {
            name: "x".into(),
            hp: 45,
        })?
        .method("alive", Player::alive)?
        .register()?;
    let raw = lua.create_userdata(Player {
        name: "x".into(),
        hp: 12,
    })?;
    lua.set_global("opaque", &raw)?;
    lua.exec(
        r#"
        local p=Player.new("A")
        local s=Second.new()
        local alive=p.alive
        local mt=debug.getmetatable(p)
        local smt=debug.getmetatable(s)
        assert(not pcall(alive,s) and not pcall(alive,io.stdin))
        debug.setmetatable(s,mt)
        assert(not pcall(alive,s) and not pcall(mt.__gc,s))
        debug.setmetatable(s,smt)
        assert(s:alive())
        debug.setmetatable(opaque,mt)
        assert(not pcall(mt.__index,opaque,'name') and not pcall(alive,opaque))
        debug.setmetatable(opaque,nil)
        local f = io.tmpfile()
        local fmt = debug.getmetatable(f)
        debug.setmetatable(f,mt)
        assert(not pcall(mt.__index,f,'name') and not pcall(mt.__gc,f))
        debug.setmetatable(f,fmt)
        assert(f:close())
    "#,
    )?;
    let foreign: LuaUserData = lua.eval("return io.stdin")?;
    assert!(!foreign.is::<Player>(&mut lua)?);
    assert_eq!(
        foreign.close(&mut lua).unwrap_err().kind(),
        ErrorKind::Conversion
    );
    assert_eq!(raw.with::<Player, _>(&mut lua, |v| v.hp)?, 12);
    let mut other = Lua::new()?;
    assert_eq!(
        raw.is::<Player>(&mut other).unwrap_err().kind(),
        ErrorKind::ForeignVm
    );
    Ok(())
}

struct Guard(Rc<Cell<usize>>);
impl Drop for Guard {
    fn drop(&mut self) {
        self.0.set(self.0.get() + 1);
    }
}

#[test]
fn explicit_close_gc_and_vm_shutdown_drop_exactly_once() -> Result<()> {
    let mut lua = Lua::new()?;
    let drops = Rc::new(Cell::new(0));
    let d = drops.clone();
    lua.class::<Guard>("Guard")?
        .constructor(move || Guard(d.clone()))?
        .field("open", |_| true)?
        .register()?;
    let closed: LuaUserData = lua.eval(
        r#"
        local old
        do local g <close> = Guard.new(); assert(g.open); old=g end
        local mt=debug.getmetatable(old)
        mt.__close(old); mt.__gc(old)
        assert(not pcall(function() return old.open end))
        return old
    "#,
    )?;
    assert_eq!(drops.get(), 1);
    assert!(!closed.close(&mut lua)?);
    drop(closed);
    for (i, mode) in ["incremental", "generational"].iter().enumerate() {
        lua.eval_with::<()>("collectgarbage(...); do local a=Guard.new(); local b=Guard.new(); debug.setmetatable(b,nil) end",*mode)?;
        lua.collect_garbage();
        lua.collect_garbage();
        assert_eq!(drops.get(), 3 + 2 * i);
    }
    let g: LuaUserData = lua.eval("return Guard.new()")?;
    assert!(g.close(&mut lua)?);
    assert_eq!(drops.get(), 6);
    let held: LuaUserData = lua.eval("return Guard.new()")?;
    let opaque = lua.create_userdata(Guard(drops.clone()))?;
    drop(lua);
    assert_eq!(drops.get(), 8);
    assert!(opaque.downgrade().upgrade().is_none() && held.downgrade().upgrade().is_none());
    Ok(())
}

#[test]
fn registration_errors_and_constructor_denial_are_atomic() -> Result<()> {
    let mut lua = Lua::new()?;
    assert!(lua.class::<i64>("Missing")?.register().is_err());
    assert!(
        lua.class::<i64>("Dup")?
            .constructor(|| 1_i64)?
            .constructor(|| 2_i64)
            .is_err()
    );
    assert!(
        lua.class::<i64>("Bad")?
            .field("size", |n| *n)?
            .method("size", |n: &i64| *n)
            .is_err()
    );
    lua.exec("assert(Missing==nil and Dup==nil and Bad==nil)")?;
    lua.class::<i64>("Number")?
        .try_constructor(|n: i64| {
            if n > 0 {
                Ok(n)
            } else {
                Err(Error::runtime("expected positive"))
            }
        })?
        .field("value", |n| *n)?
        .register()?;
    assert_eq!(
        lua.class::<i64>("Number")?
            .constructor(|| 99_i64)?
            .register()
            .unwrap_err()
            .kind(),
        ErrorKind::Duplicate
    );
    lua.exec("assert(not pcall(Number.new,0) and Number.new(42).value==42)")?;
    let drops = Rc::new(Cell::new(0));
    let d = drops.clone();
    let private = lua
        .class::<Guard>("Private")?
        .constructor(move || Guard(d.clone()))?
        .build()?;
    let new: LuaFunction = private.raw_get(&mut lua, "new")?;
    lua.exec("assert(Private==nil)")?;
    // Warm the ordinary call frames so failure occurs after construction.
    let first: LuaUserData = new.call(&mut lua, ())?;
    first.close(&mut lua)?;
    lua.collect_garbage();
    lua.set_memory_limit(Some(1));
    let error = new.call::<LuaUserData>(&mut lua, ()).unwrap_err();
    lua.set_memory_limit(None);
    assert_eq!(error.kind(), ErrorKind::Memory);
    assert_eq!(drops.get(), 2);
    let next: LuaUserData = new.call(&mut lua, ())?;
    next.close(&mut lua)?;
    assert_eq!(drops.get(), 3);
    Ok(())
}

#[test]
fn suspended_guard_survives_gc_and_closes_once() -> Result<()> {
    let mut lua = Lua::new()?;
    let drops = Rc::new(Cell::new(0));
    let counter = drops.clone();
    lua.class::<Guard>("Guard")?
        .constructor(move || Guard(counter.clone()))?
        .field("open", |_| true)?
        .register()?;
    for (i, mode) in ["incremental", "generational"].into_iter().enumerate() {
        lua.eval_with::<()>(
            r#"
            collectgarbage(...)
            worker = coroutine.create(function()
                local g <close> = Guard.new()
                coroutine.yield(g.open)
            end)
            local ok, open = coroutine.resume(worker)
            assert(ok and open)
            collectgarbage()
            "#,
            mode,
        )?;
        assert_eq!(drops.get(), i);
        lua.eval::<()>("assert(coroutine.close(worker)); worker = nil")?;
        assert_eq!(drops.get(), i + 1);
        lua.collect_garbage();
        assert_eq!(drops.get(), i + 1);
    }
    drop(lua);
    assert_eq!(drops.get(), 2);
    Ok(())
}

#[test]
fn callback_error_releases_mutable_borrow_across_coroutines() -> Result<()> {
    let mut lua = Lua::new()?;
    setup(&mut lua)?;
    lua.eval::<()>(
        r#"
        local p = Player.new('test')
        for _, mode in ipairs{'incremental', 'generational'} do
            collectgarbage(mode)
            local before = p.hp
            local worker = coroutine.create(function()
                return p:adjust(function()
                    collectgarbage()
                    return p:damage(1)
                end)
            end)
            local ok, err = coroutine.resume(worker)
            assert(not ok and tostring(err):match('conflicting'), tostring(err))
            assert(p.hp == before)
            assert(p:adjust(function(n) return n + 1 end) == before + 1)
            assert(not coroutine.close(worker))
            assert(p.hp == before + 1)
        end
        "#,
    )
}
