//! Contract for a Rust host built without the project's C adapter.
#![cfg(all(feature = "rust-api", not(feature = "c-api")))]

use rs_lua::rust_api::{Lua, Result};

#[cfg(windows)]
#[test]
fn windows_runtime_io_and_time() -> Result<()> {
    Lua::new()?.exec(
        r#"
        assert(os.setlocale("C") == "C")
        assert(io.type(io.stdout) == 'file')
        local name = os.tmpname()
        assert(name ~= os.tmpname() and not io.open(name, 'rb'))
        local f = assert(io.open(name, 'w+b'))
        assert(f:setvbuf("no"))
        assert(f:write('abc'))
        assert(f:seek('set', 1) == 1)
        assert(f:read(2) == 'bc')
        assert(f:close())
        assert(os.remove(name))
        local t = os.time()
        assert(os.difftime(t, t - 1) == 1)
        assert(os.date('!*t', 0).year == 1970)
        assert(os.time(os.date('*t', t)) == t)
        "#,
    )
}

#[test]
fn only_preload_and_lua_files() -> Result<()> {
    let mut lua = Lua::new()?;
    lua.module("host")?.constant("answer", 42)?.register()?;
    lua.exec(
        r#"
        assert(package.loadlib == nil and package.cpath == nil)
        assert(#package.searchers == 2)
        assert(require('host').answer == 42)
        package.path = './tests/native_route/?.lua'
        assert(require('strings_tables') == 'BABAAbc424974')
        package.cpath = './?.so'
        local ok, msg = pcall(require, 'missing_native_module')
        assert(not ok and not msg:find('%.so'))
        assert(require('host').answer == 42)
    "#,
    )
}

#[test]
fn protected_calls_hooks_and_continuations() -> Result<()> {
    let mut lua = Lua::new()?;
    lua.exec(include_str!("native_route/reentry.lua"))?;
    lua.exec(
        r#"
        local marker, seen = {}, 0
        local function hook() seen = seen+1 end
        debug.sethook(hook, 'c')
        assert(debug.gethook() == hook)
        debug.sethook()
        assert(seen > 0)
        local co = coroutine.create(function()
            return xpcall(function()
                coroutine.yield('pause')
                error(marker)
            end, function(err) assert(err == marker) return 'caught' end)
        end)
        local ok, value = coroutine.resume(co)
        assert(ok and value == 'pause')
        local done, success, message = coroutine.resume(co)
        assert(done and not success and message == 'caught')
        assert(coroutine.close(co))
        assert(not pcall(warn, 'ignored', {}))
        warn('@off')
        warn('multiple', 42)
        local file = assert(io.tmpfile())
        file:write('abc')
        file:seek('set')
        assert(file:read('a') == 'abc')
        file:close()
        assert(os.clock() >= 0)
    "#,
    )?;
    assert_eq!(lua.eval::<i64>("return 6 * 7")?, 42);
    Ok(())
}

#[test]
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn pack_uses_sdk_max_alignment() -> Result<()> {
    let mut lua = Lua::new()?;
    assert_eq!(lua.eval::<usize>("return string.packsize('!xXi16')")?, 16);
    assert_eq!(lua.eval::<usize>("return string.packsize('!8xXi16')")?, 8);
    Ok(())
}
