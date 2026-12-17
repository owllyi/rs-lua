//! Standalone counterpart to tests/c/official.c. tools/official.py verifies
//! the input digest, sets up helpers and checks each child process's output.
use rs_lua::rust_api::{Libraries as L, Lua, MultiValue, Value};
use std::io::Read;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let name = std::env::args().nth(1).unwrap();
    let common = L::BASE | L::TABLE | L::STRING | L::UTF8 | L::MATH;
    let debug = common | L::PACKAGE | L::DEBUG;
    let threads = L::BASE | L::PACKAGE | L::DEBUG | L::COROUTINE | L::MATH | L::STRING | L::TABLE;
    let libs = match name.as_str() {
        "@tpack.lua" | "@pm.lua" | "@vararg.lua" => common,
        "@utf8.lua" | "@bitwise.lua" | "@math.lua" => common | L::PACKAGE,
        "@strings.lua" => common | L::COROUTINE | L::IO | L::OS,
        "@sort.lua" => debug | L::OS,
        "@constructs.lua" | "@goto.lua" | "@closure.lua" => debug,
        "@calls.lua" | "@gengc.lua" => debug | L::COROUTINE,
        "@gc.lua" | "@literals.lua" => debug | L::COROUTINE | L::OS,
        "@events.lua" => debug | L::IO,
        "@nextvar.lua" => debug | L::IO | L::COROUTINE,
        "@db.lua" | "@errors.lua" => threads | L::IO,
        "@locals.lua" => threads | L::IO | L::OS,
        "@coroutine.lua" => threads | L::OS,
        "@cstack.lua" => L::BASE | L::PACKAGE | L::DEBUG | L::IO | L::COROUTINE | L::STRING,
        _ => return Err("unsupported script".into()),
    };
    let mut source = Vec::new();
    std::io::stdin().take(65536).read_to_end(&mut source)?;
    assert!((1..65536).contains(&source.len()));
    let mut lua = Lua::with_libraries(libs)?;
    let result = lua
        .load_named(&name, source)?
        .call::<MultiValue>(&mut lua, ())?;
    match (name.as_str(), result.0.as_slice()) {
        ("@calls.lua", [Value::Function(f)]) => {
            assert!(lua.eval_with::<bool>("return ... == deep", f.clone())?)
        }
        ("@locals.lua", [Value::Integer(5), Value::Function(_)])
        | ("@events.lua", [Value::Integer(12)]) => (),
        ("@calls.lua" | "@locals.lua" | "@events.lua", _) => return Err("unexpected result".into()),
        (_, values) => assert!(values.is_empty()),
    }
    Ok(())
}
