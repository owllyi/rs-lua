#![cfg(feature = "rust-api")]
use rs_lua::rust_api::*;

#[test]
fn typed_module_errors_name_the_export_before_and_after_yield() -> Result<()> {
    let mut lua = Lua::new()?;
    lua.module("quotes")?
        .function("plain", |x: i64| x)?
        .resumable_function("ask", |_, x: i64| {
            Ok(Step::yield_with(x, |_, y: i64| Ok(Step::done(y))))
        })?
        .resumable_function("poll", |_, x: i64| {
            Ok(Step::yield_with_mut(x, |_, y: i64| Ok(Resume::Returned(y))))
        })?
        .register()?;
    lua.exec(
        r#"
        local m = require('quotes')
        local missing = {}
        local function check(name, ok, err)
            assert(not ok and type(err)=='string')
            for _,part in ipairs{'quotes.'..name, 'argument #1', 'integer', 'boolean'} do
                if not err:find(part,1,true) then
                    missing[#missing+1] = name..': '..err
                    break
                end
            end
        end
        check('plain', pcall(m.plain, false))
        for _,name in ipairs{'ask','poll'} do
            check(name, coroutine.resume(coroutine.create(m[name]), false))
            local co = coroutine.create(m[name])
            assert(coroutine.resume(co, 1))
            check(name, coroutine.resume(co, false))
            local again = coroutine.create(m[name])
            assert(coroutine.resume(again, 1))
            local ok, value = coroutine.resume(again, 42)
            assert(ok and value == 42)
        end
        assert(#missing==0, table.concat(missing, '\n'))
    "#,
    )
}

#[test]
fn export_context_survives_repeated_steps_without_replacing_lua_errors() -> Result<()> {
    let mut lua = Lua::new()?;
    lua.module("events")?
        .resumable_function("stream", |_, f: LuaFunction| {
            Ok(Step::<i64>::yield_with_mut(0, move |cx, x: i64| {
                if x < 0 {
                    f.call::<()>(cx, ())?;
                }
                if x == 0 {
                    return Err(Error::runtime("stream closed"));
                }
                Ok(Resume::Yielded(x))
            }))
        })?
        .register()?;
    lua.exec(
        r#"
        local marker = {}
        local function fail() error(marker) end
        local function start()
            local co = coroutine.create(require('events').stream)
            assert(coroutine.resume(co, fail))
            for i = 1, 4 do
                local ok, n = coroutine.resume(co, i)
                assert(ok and n == i)
            end
            return co
        end
        local errors, object, wrong_type = start(), start(), start()
        package.loaded.events, package.preload.events = nil, nil
        collectgarbage()
        local ok, message = coroutine.resume(errors, 0)
        assert(not ok and message == 'events.stream: stream closed', message)
        ok, message = coroutine.resume(object, -1)
        assert(not ok and message == marker)
        ok, message = coroutine.resume(wrong_type, false)
        assert(not ok and message:find("events.stream: argument #1", 1, true))
    "#,
    )
}
