#![cfg(feature = "rust-api")]
use rs_lua::rust_api::*;

const PROGRAM: &str = r#"
    local lo, hi = ...
    local data = {"a\0b", math.maxinteger, 1.25}
    local function fold(x) return x + hi, data[1], data[2], data[3] end
    return fold(lo)
"#;

fn check_run(lua: &mut Lua, f: &LuaFunction) -> Result<()> {
    let (i, s, edge, n) = f.call::<(i64, LuaBytes, i64, f64)>(lua, (20, 22))?;
    assert_eq!((i, &s.0[..], edge, n), (42, &b"a\0b"[..], i64::MAX, 1.25));
    Ok(())
}

#[test]
fn binary_and_text_modes_are_separate_and_dumps_are_owned() -> Result<()> {
    let mut producer = Lua::new()?;
    let f = producer.load_named("@native-compat.lua", PROGRAM)?;
    let mut output = vec![];
    for strip in [false, true] {
        let bytes = f.dump(&mut producer, strip)?;
        assert!(bytes.as_bytes().starts_with(b"\x1bLua"));
        let expected: LuaBytes = producer.eval_with("return string.dump(...)", (&f, strip))?;
        assert_eq!(expected.0, bytes.as_bytes());
        assert_eq!(
            producer.load(bytes.as_bytes()).unwrap_err().kind(),
            ErrorKind::Syntax
        );
        output.push(bytes);
    }
    assert!(output[1].as_bytes().len() < output[0].as_bytes().len());
    let mut consumer = Lua::new()?;
    assert_eq!(
        f.dump(&mut consumer, false).unwrap_err().kind(),
        ErrorKind::ForeignVm
    );
    drop(producer);
    assert_eq!(
        f.dump(&mut consumer, false).unwrap_err().kind(),
        ErrorKind::Expired
    );
    for (n, bytes) in output.into_iter().enumerate() {
        let cb = consumer.create_function(move |cx, ()| cx.load_bytecode(&bytes))?;
        let run = cb.call::<LuaFunction>(&mut consumer, ())?;
        drop(cb);
        consumer.collect_garbage();
        check_run(&mut consumer, &run)?;
        let which: String = consumer.eval_with("return debug.getinfo(...,'S').source", &run)?;
        if n == 0 {
            assert_eq!(which, "@native-compat.lua")
        } else {
            assert_ne!(which, "@native-compat.lua")
        }
    }
    Ok(())
}

#[test]
fn dump_rejects_native_closures_and_binary_load_recovers_after_oom() -> Result<()> {
    let mut lua = Lua::new()?;
    let native = lua.create_function(|_, ()| Ok(()))?;
    let c: LuaFunction = lua.get_global("print")?;
    for f in [native, c] {
        assert_eq!(
            f.dump(&mut lua, true).unwrap_err().kind(),
            ErrorKind::Conversion
        );
    }
    let f = lua.load(PROGRAM)?;
    let bytes = f.dump(&mut lua, false)?;
    lua.set_memory_limit(Some(1));
    assert_eq!(
        lua.load_bytecode(&bytes).unwrap_err().kind(),
        ErrorKind::Memory
    );
    lua.set_memory_limit(None);
    let run = lua.load_bytecode(&bytes)?;
    check_run(&mut lua, &run)
}

#[test]
#[ignore = "requires a separately built upstream Lua 5.5.1; run make check-native"]
fn official_binary_exchange() -> Result<()> {
    #[cfg(not(windows))]
    use std::io::Write;
    use std::process::Command;
    #[cfg(not(windows))]
    use std::process::Stdio;
    let src = std::env::var_os("LUA_SRC").expect("set LUA_SRC to the upstream src directory");
    let reference = std::path::Path::new(&src).join("lua");
    let run = |cmd: &str, data: &[u8]| {
        // The Windows CRT translates CRLF and Ctrl-Z on text-mode pipes.
        #[cfg(windows)]
        {
            let dir = std::env::temp_dir().join(format!("lua-exchange-{}", std::process::id()));
            std::fs::create_dir(&dir).unwrap();
            std::fs::write(dir.join("input"), data).unwrap();
            let script = format!(
                "io.input(assert(io.open('input','rb')));io.output(assert(io.open('output','wb')));{cmd}"
            );
            let result = Command::new(
                reference
                    .canonicalize()
                    .or_else(|_| reference.with_extension("exe").canonicalize())
                    .unwrap(),
            )
            .current_dir(&dir)
            .args(["-E", "-e", &script])
            .output()
            .unwrap();
            let bytes = std::fs::read(dir.join("output"));
            std::fs::remove_file(dir.join("input")).unwrap();
            if bytes.is_ok() {
                std::fs::remove_file(dir.join("output")).unwrap();
            }
            std::fs::remove_dir(dir).unwrap();
            assert!(
                result.status.success() && result.stderr.is_empty(),
                "{result:?}"
            );
            bytes.unwrap()
        }
        #[cfg(not(windows))]
        {
            let mut child = Command::new(&reference)
                .args(["-E", "-e", cmd])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap();
            child.stdin.take().unwrap().write_all(data).unwrap();
            let out = child.wait_with_output().unwrap();
            assert!(out.status.success() && out.stderr.is_empty(), "{out:?}");
            out.stdout
        }
    };
    let mut lua = Lua::new()?;
    let f = lua.load_named("@native-compat.lua", PROGRAM)?;
    for strip in [true, false] {
        let c = run(
            &format!(
                r#"local f=assert(load(io.read('a'),'@native-compat.lua','t'));io.write(string.dump(f,{strip}))"#
            ),
            PROGRAM.as_bytes(),
        );
        let rust = f.dump(&mut lua, strip)?.into_bytes();
        assert_eq!(rust, c);
        let answer = run(
            r#"local f=assert(load(io.read('a'),'=native','b'));local x,s,y,z=f(20,22);assert(s=='a\0b' and y==math.maxinteger and z==1.25);io.write(x)"#,
            &rust,
        );
        assert_eq!(answer, b"42");
        // SAFETY: bytes from our configured, trusted upstream compiler.
        let image = unsafe { Bytecode::from_trusted_bytes(c)? };
        let loaded = lua.load_bytecode(&image)?;
        check_run(&mut lua, &loaded)?;
    }
    Ok(())
}

#[test]
fn dictionary_oom_keeps_the_source_and_output_independent() -> Result<()> {
    let mut lua = Lua::new()?;
    let names = (0..270)
        .map(|i| format!("'long identifier shared by both functions\\0{:08}'", i))
        .collect::<Vec<_>>()
        .join(",");
    let f = lua.load(format!(
        "return #{{{names}}}, function() return #{{{names}}} end"
    ))?;
    for mode in ["generational", "incremental"] {
        lua.exec(format!("collectgarbage('{mode}')"))?;
        for strip in [false, true] {
            let saved = f.dump(&mut lua, strip)?;
            let mut failed = 0;
            for margin in [
                0, 24, 80, 150, 260, 500, 960, 2100, 4200, 8300, 16500, 65536,
            ] {
                lua.collect_garbage();
                let baseline = lua.used_memory();
                lua.set_memory_limit(Some(baseline + margin));
                let dumped = f.dump(&mut lua, strip);
                lua.set_memory_limit(None);
                match dumped {
                    Err(e) => {
                        assert_eq!(e.kind(), ErrorKind::Memory);
                        failed += 1;
                    }
                    Ok(b) => assert_eq!(b.as_bytes(), saved.as_bytes()),
                }
                lua.collect_garbage();
                assert_eq!(f.dump(&mut lua, strip)?.as_bytes(), saved.as_bytes());
            }
            assert!(failed > 0 && failed < 12);
            let image = lua.load_bytecode(&saved)?;
            let (count, inner) = image.call::<(i64, LuaFunction)>(&mut lua, ())?;
            assert_eq!((count, inner.call::<i64>(&mut lua, ())?), (270, 270));
        }
    }
    Ok(())
}
