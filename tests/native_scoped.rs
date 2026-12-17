#![cfg(feature = "rust-api")]
use rs_lua::rust_api::*;

struct Mutate;
impl IntoLua for Mutate {
    fn into_lua(self, cx: &mut Context<'_>) -> Result<Value> {
        cx.exec("assert(debug.setlocal(2,1,nil));collectgarbage();collectgarbage()")?;
        Ok(Value::Boolean(true))
    }
}

#[test]
fn scoped_string_pin_survives_reentry_and_debug_slot_change() -> Result<()> {
    let mut lua = Lua::new()?;
    let f = lua.create_raw_function(|a, r| {
        a.with_bytes(1, |bytes| -> Result<()> {
            assert_eq!(bytes.len(), 50001);
            r.push(Mutate)?;
            assert_eq!(bytes[0], 255);
            assert!(bytes[1..].iter().all(|&b| b == 42));
            r.push_bytes(bytes)?;
            Ok(())
        })??;
        assert!(matches!(a.get::<Value>(1)?, Value::Nil));
        Ok(())
    })?;
    lua.set_global("echo", f)?;
    for mode in ["generational", "incremental"] {
        lua.eval_with::<()>(
            r#"
            collectgarbage(...)
            for i=1,10 do
               local ok,data = echo(string.char(255)..string.rep('*',50000))
               assert(ok and data==string.char(255)..string.rep('*',50000))
            end
        "#,
            mode,
        )?;
    }
    Ok(())
}

#[test]
fn stack_transfer_is_scoped_to_one_thread() -> Result<()> {
    let mut lua = Lua::new()?;
    let other = std::cell::RefCell::new(Lua::new()?);
    let foreign = other.borrow_mut().load("return ...")?;
    let echo = lua.create_raw_function(move |a, r| {
        assert!(a.is_table(1)?);
        assert!(a.with_bytes(1, |_| ()).is_err());
        assert!(a.is_table(0).is_err());
        let e = foreign
            .call_scoped(
                &mut *other.borrow_mut(),
                |out| out.push_argument(a, 1),
                |_| Ok(()),
            )
            .unwrap_err();
        assert_eq!(e.kind(), ErrorKind::ForeignVm);
        for n in [1, 2, 3, 4] {
            r.push_argument(a, n)?;
        }
        Ok(())
    })?;
    let t = lua.create_table()?;
    let data = [0, 255, 1, 254, 0];
    let size = echo.call_scoped(
        &mut lua,
        |r| {
            r.push(&t)?;
            r.push_bytes(&data)?;
            r.push(false)
        },
        |a| {
            assert_eq!(a.len(), 4);
            assert!(a.same_table(1, &t)? && !a.same_table(2, &t)?);
            assert!(!a.get::<bool>(3)?);
            assert!(matches!(a.get::<Value>(4)?, Value::Nil));
            a.with_bytes(2, |v| {
                assert_eq!(v, data);
                v.len()
            })
        },
    )?;
    assert_eq!(size, data.len());
    Ok(())
}

#[test]
fn long_string_push_steps_gc_and_restores_failed_calls() -> Result<()> {
    let mut lua = Lua::new()?;
    let f = lua.load("return ...")?;
    let s = vec![15; 32 * 1024];
    for _ in 0..1500 {
        let n = f.call_scoped(
            &mut lua,
            |r| r.push_bytes(&s),
            |a| a.with_bytes(1, |v| v.len()),
        )?;
        assert_eq!(n, s.len());
    }
    assert!(lua.used_memory() < 8 * 1024 * 1024, "{}", lua.used_memory());
    let e = f
        .call_scoped(
            &mut lua,
            |r| {
                r.push(1)?;
                Err(Error::runtime("input"))
            },
            |_| Ok(()),
        )
        .unwrap_err();
    assert_eq!(e.message(), "input");
    let e = f
        .call_scoped(&mut lua, |r| r.push(1), |a| a.with_bytes(1, |_| ()))
        .unwrap_err();
    assert_eq!(e.kind(), ErrorKind::Conversion);
    assert_eq!(f.call::<usize>(&mut lua, 42)?, 42);
    Ok(())
}

#[test]
fn checked_primitives_match_owned_conversions_and_keep_stack_balanced() -> Result<()> {
    let mut lua = Lua::new()?;
    let echo = lua.load("return ...")?;
    let raw = lua.create_raw_function(|a, r| {
        r.push_integer(a.integer(1)?)?;
        r.push_number(a.number(2)?)?;
        r.push_boolean(a.boolean(3)?)?;
        Ok(())
    })?;
    for f in [&raw, &echo] {
        for (i, n, b) in [(i64::MIN, -0.0_f64, false), (i64::MAX, f64::INFINITY, true)] {
            let result = f.call_scoped(
                &mut lua,
                |r| {
                    r.push_integer(i)?;
                    r.push_number(n)?;
                    r.push_boolean(b)
                },
                |a| Ok((a.integer(1)?, a.number(2)?, a.boolean(3)?)),
            )?;
            assert_eq!(
                (result.0, result.1.to_bits(), result.2),
                (i, n.to_bits(), b)
            );
        }
        let result = f.call::<(i32, f64, bool)>(&mut lua, (-13.0, 14, false))?;
        assert_eq!(result, (-13, 14.0, false));
    }
    for v in [
        Value::Number(0.5),
        Value::Number(f64::NAN),
        Value::Number(f64::INFINITY),
        Value::Number(9_223_372_036_854_775_808.0),
        Value::String(LuaBytes(b"12".to_vec())),
        Value::Boolean(false),
        Value::Nil,
    ] {
        let message = i64::from_lua(v.clone(), &mut lua.context())
            .unwrap_err()
            .to_string();
        let e = echo.call::<i64>(&mut lua, v.clone()).unwrap_err();
        assert_eq!(e.message(), format!("argument #1: {message}"));
        assert_eq!(
            raw.call::<()>(&mut lua, (v, 1, true))
                .unwrap_err()
                .message(),
            e.message()
        );
    }
    for (a, b) in [("1", "2"), ("2.5", "3")] {
        let err = raw.call::<()>(&mut lua, (1, a, b)).unwrap_err();
        assert!(
            err.message()
                .contains("argument #2: expected number, got string")
        );
    }
    assert!(
        raw.call::<()>(&mut lua, (1, 2, 3))
            .unwrap_err()
            .message()
            .contains("argument #3")
    );
    assert!(echo.call::<u8>(&mut lua, 256).is_err());
    assert!(echo.call::<()>(&mut lua, u64::MAX).is_err());
    assert_eq!(echo.call::<i64>(&mut lua, 42)?, 42);
    Ok(())
}
