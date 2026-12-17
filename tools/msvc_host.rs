use rs_lua::rust_api::*;
fn main() {
    let mut lua = Lua::new().unwrap();
    let path = std::env::args_os().nth(1).unwrap();
    // Only run on local fixtures produced by the trusted official compiler.
    let bytes = unsafe { Bytecode::from_trusted_bytes(std::fs::read(path).unwrap()).unwrap() };
    let f = lua.load_bytecode(&bytes).unwrap();
    let start = std::time::Instant::now();
    let value = f.call::<Value>(&mut lua, ()).unwrap();
    let ns = start.elapsed().as_nanos();
    match value {
        Value::Integer(i) => println!("i{i} {ns}"),
        Value::Number(n) => println!("f{:016x} {ns}", n.to_bits()),
        _ => panic!("expected numeric result"),
    }
}
