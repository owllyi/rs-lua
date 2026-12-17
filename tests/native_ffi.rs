//! Cross the dynamic-module boundary using a single loaded Lua C API.
#![cfg(all(feature = "rust-api", feature = "c-api", target_os = "linux"))]

use rs_lua::rust_api::*;
use std::env;
use std::path::PathBuf;
use std::process::Command;

struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

// The shell entry selects both CLIs. A regular native cargo test still
// builds the same module and runs all of the in-process assertions.
const COMMON: &str = r#"
    local path = ... or assert(os.getenv("RS_LUA_TEST_SO"))
    local open = assert(package.loadlib(path, "luaopen_native_ffi"))
    local c = open()
    local function kind(f, expected)
        local is_c, has_pointer = c.inspect(f)
        assert(is_c == expected and has_pointer == expected)
    end
    local function check_steps(ask)
        local token = {}
        for _, fail in ipairs{false, true} do
            local t = coroutine.create(function()
                return c.protected_step(ask, 40, token)
            end)
            local a = table.pack(c.drive(t))
            assert(a.n == 3 and a[1] == 1 and a[2] == 40 and a[3] == nil)
            collectgarbage()
            local b = table.pack(c.drive(t, 2, fail))
            assert(b[1] == 0 and coroutine.status(t) == 'dead')
            if fail then
                assert(b.n == 3 and b[2] == 2 and b[3] == token)
            else
                assert(b.n == 4 and b[2] == 1 and b[3] == 42 and b[4] == token)
            end
        end
    end
    check_steps(function(x, token)
        local y, fail = coroutine.yield(x, nil)
        if fail then error(token) end
        return x+y, token
    end)
    c.check_steps = check_steps
    local function lua_fn(x) return x + 1 end
    kind({}, false)
    kind(lua_fn, false)
    kind(c.identity, true)
    kind(open, true)
    assert(not pcall(c.detach, lua_fn))
    assert(c.detach(c.identity) == c.identity)
    assert(c.invoke(lua_fn, 41) == 42)
    assert(c.invoke(c.detach(c.identity), 17) == 17)
    local a = table.pack(c.attempt(c.identity, 42, nil, "x", nil))
    assert(a.n == 5 and a[1] == 0 and a[2] == 42 and a[3] == nil and a[4] == "x" and a[5] == nil)
    local token = {}
    local err = table.pack(c.attempt(c.fail, token))
    assert(err.n == 2 and err[1] == 2 and err[2] == token)
    local passed, sibling = pcall(c.sibling_error, token)
    assert(not passed and sibling == token)
    local f = c.capture(token)
    kind(f, true)
    assert(f() == token and debug.getinfo(f, "Su").what == "C")
    local name, obj = debug.getupvalue(f, 1)
    assert(name == "" and obj == token and debug.getupvalue(f, 2) == nil)
    assert(debug.setupvalue(f, 1, 19) == "" and f() == 19)
    assert(c.first_upvalue(f) == 19 and c.rebind(f, 23)() == 23)
    local bare = c.detach(f)
    assert(c.same_entry(bare, f) and bare ~= f)
    assert(debug.getupvalue(bare, 1) == nil and not pcall(bare))
    collectgarbage()
    assert(c.invoke(f) == 19)
    if not (...) then io.write("native_ffi completed\n") end
    return c
"#;

#[test]
fn native_ffi() -> Result<()> {
    let path = env::temp_dir().join(format!("rs-lua-ffi-{}", std::process::id()));
    std::fs::create_dir(&path).unwrap();
    let scratch = Scratch(path);
    let library = scratch.0.join("native_ffi.so");
    let cc = env::var_os("CC").unwrap_or_else(|| "cc".into());
    assert!(
        Command::new(cc)
            .args([
                "-std=c11",
                "-O2",
                "-fPIC",
                "-shared",
                "-Wall",
                "-Wextra",
                "-Werror",
                "-Isrc/c_api/include",
                "tests/c/native_ffi.c",
                "-o"
            ])
            .arg(&library)
            .status()
            .unwrap()
            .success()
    );
    if let Some(reference) = env::var_os("RS_LUA_FFI_REFERENCE") {
        let candidate = env::var_os("RS_LUA_FFI_CANDIDATE").expect("missing rs-lua CLI");
        for exe in [reference, candidate] {
            let result = Command::new(&exe)
                .args(["-E", "-e", COMMON])
                .env("RS_LUA_TEST_SO", &library)
                .output()
                .unwrap();
            assert!(
                result.status.success()
                    && result.stdout == b"native_ffi completed\n"
                    && result.stderr.is_empty(),
                "{exe:?}: {result:?}"
            );
            println!("{exe:?} C module passed");
        }
    }
    let mut lua = Lua::new()?;
    let module: LuaTable = lua.eval_with(COMMON, library.to_str().unwrap())?;
    let invoke: LuaFunction = module.get(&mut lua, "invoke")?;
    let identity: LuaFunction = module.get(&mut lua, "identity")?;
    lua.set_global("c", module)?;
    let ask = lua.create_resumable(|_, (x, token): (i64, LuaTable)| {
        Ok(Step::yield_with(
            (x, Value::Nil),
            move |cx, (y, fail): (i64, bool)| {
                if fail {
                    cx.eval_with::<()>("error(...)", &token)?;
                }
                Ok(Step::done((x + y, token)))
            },
        ))
    })?;
    lua.eval_with::<()>("c.check_steps(...)", ask)?;
    // The native callback is reachable solely through the C closure.
    // The weak Rust reference observes its capture, not a Lua root.
    let token = std::rc::Rc::new(42_i64);
    let weak = std::rc::Rc::downgrade(&token);
    let held = lua.create_function(move |_, ()| Ok(*token))?;
    lua.eval_with::<()>("keeper = c.capture(...)", held)?;
    lua.collect_garbage();
    assert!(weak.upgrade().is_some());
    lua.exec(
        r#"
        local f = c.first_upvalue(keeper)
        assert(f == keeper() and c.invoke(f) == 42)
        assert(debug.setupvalue(keeper, 1, nil) == "")
    "#,
    )?;
    lua.collect_garbage();
    lua.collect_garbage();
    assert!(weak.upgrade().is_none());
    let bias = 9_i64;
    let add = lua.create_function(move |_, x: i64| Ok(x + bias))?;
    lua.set_global("add", &add)?;
    let partial = lua.create_raw_function(|args, out| {
        out.push(77)?;
        args.context().collect_garbage();
        if args.get::<bool>(1)? {
            return Err(Error::runtime("partial native result"));
        }
        out.push(Value::Nil)
    })?;
    lua.set_global("partial", partial)?;
    let bounce = lua.create_function(
        |cx, (f, callback, arg): (LuaFunction, LuaFunction, Value)| {
            cx.collect_garbage();
            f.call::<MultiValue>(cx, (callback, arg))
        },
    )?;
    lua.set_global("bounce", &bounce)?;
    lua.exec(
        r#"
        local expected = "Rust callback requires its original closure"
        for _, f in ipairs{add, partial, bounce} do
            local is_c, ptr = c.inspect(f)
            assert(is_c and ptr)
            local info = debug.getinfo(f, "Su")
            assert(info.what == "C" and info.nups == 0)
            assert(debug.getupvalue(f, 1) == nil and debug.setupvalue(f, 1, 99) == nil)
            assert(select('#', c.first_upvalue(f)) == 0)
            local rebound = c.rebind(f, 99)
            assert(c.first_upvalue(rebound) == 99)
            local code, message = c.attempt(rebound, 33)
            assert(code == 2 and message == expected, tostring(message))
            local bare = c.detach(f)
            assert(bare ~= f and c.same_entry(f, bare))
            local status, message = c.attempt(bare, 33)
            assert(status == 2 and message == expected, tostring(message))
            local ok, msg = pcall(bare)
            assert(not ok and msg == expected)
        end
        assert(not c.same_entry(add, c.identity))
        assert(c.same_entry(add, partial) and add ~= partial)
        assert(c.attempt(c.identity) == 0)
        local saved = c.capture(add)
        for _, mode in ipairs{"incremental", "generational"} do
            collectgarbage(mode); collectgarbage(); collectgarbage()
            assert(c.invoke(saved(), 33) == 42)
            local err = table.pack(c.attempt(partial, true))
            assert(err.n == 2 and err[1] == 2 and err[2] == "partial native result")
            local ok = table.pack(c.attempt(partial, false))
            assert(ok.n == 3 and ok[1] == 0 and ok[2] == 77 and ok[3] == nil)
            local token = {}
            local status, obj = c.attempt(bounce, c.invoke, c.fail, token)
            assert(status == 2 and obj == token)
            assert(c.invoke(bounce, c.invoke, saved(), 33) == 42)
        end
    "#,
    )?;
    let token = lua.create_table()?;
    let fail: LuaFunction = lua.eval("return c.fail")?;
    let err = bounce
        .call::<()>(&mut lua, (&invoke, fail, &token))
        .unwrap_err();
    let Some(Value::Table(obj)) = err.object() else {
        panic!("{err:?}")
    };
    assert!(obj.same(&mut lua, &token)?);
    // There may be no active C guard on the main thread, or an older
    // one below the native callback. Neither may receive this error.
    for inner in [
        "c.sibling_error(x)",
        "c.attempt(c.sibling_error,x)",
        "coroutine.wrap(function() c.sibling_error(x) end)()",
    ] {
        for pause in ["", "coroutine.yield(7)"] {
            let f = lua.load(format!(
                r#"
                local x=...
                local guard <close> = setmetatable({{}},{{__close=function(_,err)
                    assert(err==x)
                    captures=captures+1
                end}})
                {pause}
                {inner}
                error("sibling error was ignored")
            "#
            ))?;
            let suspended = !pause.is_empty();
            let check = move |cx: &mut Context<'_>, x: LuaTable| -> Result<bool> {
                let child = f.thread(cx)?;
                cx.set_global("captures", 0)?;
                let err = if suspended {
                    assert_eq!(child.resume::<i64>(cx, &x)?, Resume::Yielded(7));
                    child.resume::<()>(cx, ()).unwrap_err()
                } else {
                    child.resume::<()>(cx, &x).unwrap_err()
                };
                assert_eq!(child.status(cx)?, ThreadStatus::Error);
                assert_eq!(cx.get_global::<i64>("captures")?, 0);
                cx.collect_garbage();
                for e in [err, child.close(cx).unwrap_err()] {
                    let Some(Value::Table(object)) = e.object() else {
                        panic!("{e:?}")
                    };
                    assert!(object.same(cx, &x)?);
                }
                assert_eq!(cx.get_global::<i64>("captures")?, 1);
                assert_eq!(child.status(cx)?, ThreadStatus::Dead);
                Ok(true)
            };
            assert!(check(&mut lua.context(), token.clone())?);
            let callback = lua.create_function(check)?;
            lua.eval_with::<()>(
                "local f,x=...;assert(c.invoke(f,x));assert(1+1==2)",
                (&callback, &token),
            )?;
        }
    }
    lua.exec("c=nil; add=nil; partial=nil; bounce=nil")?;
    lua.collect_garbage();
    assert_eq!(invoke.call::<i64>(&mut lua, (&add, 33))?, 42);
    assert_eq!(bounce.call::<i64>(&mut lua, (&invoke, &add, 33))?, 42);
    assert_eq!(
        identity.call::<(i64, Option<i64>)>(&mut lua, (42, Value::Nil))?,
        (42, None)
    );
    Ok(())
}
