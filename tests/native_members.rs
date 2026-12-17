#![cfg(feature = "rust-api")]
use rs_lua::rust_api::*;

#[test]
fn require_preserves_first_load_cache_and_replacement() -> Result<()> {
    let mut lua = Lua::new()?;
    lua.exec(
        r#"
        package.preload["example.math"] = function(name, source)
          assert(name == "example.math" and source == ":preload:")
          return { add = function(a,b) return a+b,nil,a-b end }
        end
    "#,
    )?;
    let (module, data) = lua.require::<(LuaTable, String)>("example.math")?;
    assert_eq!(data, ":preload:");
    let cached = lua.require::<MultiValue>("example.math")?;
    let [Value::Table(other)] = cached.0.as_slice() else {
        panic!("cache arity")
    };
    assert!(module.same(&mut lua, other)?);
    assert_eq!(
        module.call_function::<(i64, Option<i64>, i64)>(&mut lua, "add", (37, 5))?,
        (42, None, 32)
    );
    lua.module("native.mul")?
        .function("mul", |x: i64, y: i64| x * y)?
        .register()?;
    let module = lua.require::<LuaTable>("native.mul")?;
    assert_eq!(module.call_function::<i64>(&mut lua, "mul", (7, 6))?, 42);
    lua.exec("require=function(name) return name,nil,42 end")?;
    let name = LuaBytes(vec![255, 0, b'x']);
    assert_eq!(
        lua.require::<(LuaBytes, Option<i32>, i32)>(&name)?,
        (name, None, 42)
    );
    let mut bare = Lua::with_libraries(Libraries::NONE)?;
    assert_eq!(
        bare.require::<Value>("missing").unwrap_err().kind(),
        ErrorKind::Runtime
    );
    assert_eq!(bare.eval::<i64>("return 42")?, 42);
    Ok(())
}

struct Reenter;
impl IntoLua for Reenter {
    fn into_lua(self, cx: &mut Context<'_>) -> Result<Value> {
        cx.exec("local t={}; for i=1,2000 do t[i]={i} end; collectgarbage()")?;
        cx.collect_garbage();
        Ok(Value::Integer(40))
    }
}

#[test]
fn ephemeral_callee_survives_argument_conversion_and_gc() -> Result<()> {
    let mut lua = Lua::new()?;
    let t = lua.eval::<LuaTable>(
        r#"
      lookups=0
      local t={2,3,bias=2}
      return setmetatable(t, {
        __index=function(self, key)
          lookups=lookups+1
          if key == 'method' then
            return function(receiver, x, y)
              assert(receiver==self and y==nil)
              return receiver.bias+x,nil,self
            end
          elseif key == 5 then
            return setmetatable({n=2}, {__call=function(f, x) return x+f.n end})
          else
            return function(...) return select('#',...),key end
          end
        end,
        __len=function(self) return self end
      })
    "#,
    )?;
    for _ in 0..16 {
        let (n, nil, owner) = t.call_method::<(i64, Option<i64>, LuaTable)>(
            &mut lua,
            "method",
            (Reenter, None::<i32>),
        )?;
        assert_eq!((n, nil), (42, None));
        assert!(t.same(&mut lua, &owner)?);
        assert_eq!(t.call_function::<i64>(&mut lua, 5, Reenter)?, 42);
        let key = LuaBytes(vec![b'a', 0, 255]);
        assert_eq!(
            t.call_function::<(usize, LuaBytes)>(&mut lua, &key, ())?,
            (0, key)
        );
    }
    assert_eq!(lua.get_global::<i64>("lookups")?, 48);
    let owner = t.length::<LuaTable>(&mut lua)?;
    assert!(owner.same(&mut lua, &t)?);
    assert_eq!(t.raw_len(&mut lua)?, 2);
    assert_eq!(
        t.length::<i64>(&mut lua).unwrap_err().kind(),
        ErrorKind::Conversion
    );
    lua.collect_garbage();
    assert_eq!(lua.eval::<i64>("return 42")?, 42);
    Ok(())
}

#[test]
fn userdata_methods_use_the_live_receiver() -> Result<()> {
    struct Counter(i64);
    impl Counter {
        fn add(&mut self, x: i64) -> i64 {
            self.0 += x;
            self.0
        }
    }
    let mut lua = Lua::new()?;
    lua.class::<Counter>("Counter")?
        .constructor(Counter)?
        .method_mut("add", Counter::add)?
        .register()?;
    let class = lua.get_global::<LuaTable>("Counter")?;
    let c = class.call_function::<LuaUserData>(&mut lua, "new", 40)?;
    assert_eq!(c.call_method::<i64>(&mut lua, "add", 2)?, 42);
    assert_eq!(c.with::<Counter, _>(&mut lua, |v| v.0)?, 42);
    assert_eq!(
        c.length::<Value>(&mut lua).unwrap_err().kind(),
        ErrorKind::Runtime
    );
    lua.set_global("c", &c)?;
    lua.exec("debug.getmetatable(c).__len=function(a,b) assert(a==c and b==c);collectgarbage();return 'bytes' end")?;
    assert_eq!(c.length::<String>(&mut lua)?, "bytes");
    assert!(c.close(&mut lua)?);
    assert!(c.call_method::<i64>(&mut lua, "add", 1).is_err());
    assert!(!c.close(&mut lua)?);
    assert_eq!(lua.eval::<i64>("return 42")?, 42);
    Ok(())
}

#[test]
fn calls_validate_receivers_keys_and_arguments() -> Result<()> {
    let mut lua = Lua::new()?;
    let mut other = Lua::new()?;
    let t = lua.eval::<LuaTable>("return {f=function(a,x) return x end,42}")?;
    let v = other.create_table()?;
    for e in [
        t.call_function::<()>(&mut other, "f", ()).unwrap_err(),
        t.call_method::<()>(&mut lua, &v, ()).unwrap_err(),
        t.call_method::<()>(&mut lua, "f", &v).unwrap_err(),
        t.length::<usize>(&mut other).unwrap_err(),
    ] {
        assert_eq!(e.kind(), ErrorKind::ForeignVm)
    }
    assert_eq!(t.call_method::<i64>(&mut lua, "f", 42)?, 42);
    assert_eq!(t.length::<usize>(&mut lua)?, 1);
    drop(lua);
    assert_eq!(
        t.call_method::<()>(&mut other, "f", ()).unwrap_err().kind(),
        ErrorKind::Expired
    );
    assert_eq!(
        t.length::<usize>(&mut other).unwrap_err().kind(),
        ErrorKind::Expired
    );
    assert_eq!(other.eval::<i64>("return 42")?, 42);
    Ok(())
}

#[test]
fn nested_errors_preserve_objects_and_outer_handler() -> Result<()> {
    let mut lua = Lua::new()?;
    lua.exec(
        r#"
      calls=0
      marker={42}
      package.preload.test=function()
        local function fail() error(marker,0) end
        return setmetatable({
          raise=fail, callable=setmetatable({},{__call=fail}),
          suspend=function() return coroutine.yield('no') end,
          answer=function() return 42 end
        },{__index=fail, __len=fail})
      end
    "#,
    )?;
    let f = lua.create_function(|cx, ()| {
        let t = cx.require::<LuaTable>("test")?;
        let marker = cx.get_global::<LuaTable>("marker")?;
        for err in [
            t.call_method::<()>(cx, "missing", ()).unwrap_err(),
            t.call_function::<()>(cx, "raise", ()).unwrap_err(),
            t.call_method::<()>(cx, "callable", ()).unwrap_err(),
            t.length::<i64>(cx).unwrap_err(),
        ] {
            assert_eq!(err.kind(), ErrorKind::Runtime);
            let Some(Value::Table(actual)) = err.object() else {
                panic!("lost Lua error object")
            };
            cx.collect_garbage();
            assert!(marker.same(cx, actual)?);
        }
        assert_eq!(
            t.call_function::<()>(cx, "suspend", ()).unwrap_err().kind(),
            ErrorKind::Runtime
        );
        t.call_function::<i64>(cx, "answer", ())
    })?;
    lua.set_global("test", &f)?;
    lua.exec(
        r#"
        local function handler(e) calls=calls+1; return e end
        local function run()
          local ok,n=xpcall(test,handler)
          assert(ok and n==42 and calls==0,tostring(n))
          local ok,err=xpcall(function() test();error(marker,0) end,handler)
          assert(not ok and err==marker and calls==1)
        end
        local co=coroutine.create(run)
        local ok,why=coroutine.resume(co)
        assert(ok,why)
        assert(coroutine.status(co)=='dead')
    "#,
    )?;
    Ok(())
}

#[test]
fn lookup_and_argument_denials_restore_the_call_frame() -> Result<()> {
    let mut lua = Lua::new()?;
    let t = lua.eval::<LuaTable>(
        r#"
        local function alloc() return string.rep("x", 131072) end
        return setmetatable({payload=alloc,f=function(self,x) return x end},
            {__len=alloc,__index=alloc})
    "#,
    )?;
    for _ in 0..4 {
        lua.collect_garbage();
        let limit = lua.used_memory() + 4096;
        lua.set_memory_limit(Some(limit));
        let errors = [
            t.call_method::<LuaBytes>(&mut lua, "payload", ())
                .unwrap_err(),
            t.call_function::<()>(&mut lua, "missing", ()).unwrap_err(),
            t.call_method::<()>(&mut lua, "f", LuaBytes(vec![1; 131072]))
                .unwrap_err(),
            t.length::<LuaBytes>(&mut lua).unwrap_err(),
        ];
        lua.set_memory_limit(None);
        for err in errors {
            assert_eq!(err.kind(), ErrorKind::Memory, "{err:?}")
        }
        assert_eq!(t.call_method::<i64>(&mut lua, "f", 42)?, 42);
        assert_eq!(t.length::<LuaBytes>(&mut lua)?.0.len(), 131072);
    }
    Ok(())
}

#[cfg(panic = "unwind")]
#[test]
fn panicking_argument_does_not_leave_receiver_or_callee() -> Result<()> {
    struct Bad;
    impl IntoLua for Bad {
        fn into_lua(self, _: &mut Context<'_>) -> Result<Value> {
            panic!("argument")
        }
    }
    let mut lua = Lua::new()?;
    let t = lua.eval::<LuaTable>("return {f=function(self,a,b) return a+b end}")?;
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        t.call_method::<()>(&mut lua, "f", (20, Bad))
    }));
    assert!(r.is_err());
    lua.collect_garbage();
    assert_eq!(t.call_method::<i64>(&mut lua, "f", (20, 22))?, 42);
    Ok(())
}

#[test]
fn malformed_single_value_writer_cannot_shift_operands() -> Result<()> {
    struct WrongArity(usize);
    impl IntoLua for WrongArity {
        fn into_lua(self, _: &mut Context<'_>) -> Result<Value> {
            Ok(Value::Nil)
        }
        fn write_one(self, out: &mut Results<'_>) -> Result<()> {
            for _ in 0..self.0 {
                out.push_integer(42)?;
            }
            Ok(())
        }
    }
    let mut lua = Lua::new()?;
    let t = lua.eval::<LuaTable>("return { [42] = function() return 42 end, x=10 }")?;
    for n in [0, 2] {
        for err in [
            t.call_method::<()>(&mut lua, WrongArity(n), ())
                .unwrap_err(),
            t.get::<Value>(&mut lua, WrongArity(n)).unwrap_err(),
            t.raw_set(&mut lua, WrongArity(n), "x").unwrap_err(),
            t.set(&mut lua, "x", WrongArity(n)).unwrap_err(),
        ] {
            assert_eq!(err.kind(), ErrorKind::Conversion)
        }
        assert_eq!(t.get::<i64>(&mut lua, "x")?, 10);
        assert_eq!(t.call_function::<i64>(&mut lua, 42, ())?, 42);
    }
    Ok(())
}
