use rs_lua::rust_api::{Bytecode,Lua,Result};
#[unsafe(no_mangle)] pub static mut measure_direct:i32=0;
fn main()->Result<()> {
 unsafe {measure_direct=std::env::var_os("DIRECT").is_some() as i32;}
 let mut l=Lua::new()?;
 l.register_module(|cx| cx.module("bench")?.function("pass", |x:i64|x)?.register())?;
 // Only compiled together with fresh local Lua 5.5.1 output from host.lua.
 let b=unsafe{Bytecode::from_trusted_bytes(include_bytes!("host.lc").to_vec())?};
 let mut a=std::env::args().skip(1);
 l.load_bytecode(&b)?.call::<()>(&mut l,(a.next().unwrap(),a.next().unwrap().parse::<i64>().unwrap()))
}
