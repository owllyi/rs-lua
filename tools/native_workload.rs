use rs_lua::rust_api::{Lua, Result, lua_module};

#[lua_module]
mod telemetry {
    use rs_lua::rust_api::LuaBytes;

    #[lua_function]
    pub(super) fn analyze(frame: LuaBytes) -> (i64, i64, i64) {
        decode(&frame.0)
    }

    pub(super) fn decode(frame: &[u8]) -> (i64, i64, i64) {
        assert!(frame.len() >= 4 && frame.len().is_multiple_of(2));
        let mut words = frame.chunks_exact(2);
        let id = u16::from_le_bytes(words.next().unwrap().try_into().unwrap());
        let mut total = 0;
        let mut peak = 0;
        for pair in words {
            let x = i64::from(i16::from_le_bytes(pair.try_into().unwrap()));
            total += x;
            peak = peak.max(x.abs());
        }
        (i64::from(id), total, peak)
    }
}

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let role = args.next().unwrap();
    let mut lua = Lua::new()?;
    match role.as_str() {
        "host_c" => (),
        "manual" => lua.register_module(|cx| {
            cx.module("telemetry")?
                .function("analyze", telemetry::analyze)?
                .register()
        })?,
        "macro" => lua.register_module(telemetry::module)?,
        "scoped" => lua.register_module(|cx| {
            cx.module("telemetry")?
                .raw_function("analyze", |args, out| {
                    let (id, total, peak) = args.with_bytes(1, telemetry::decode)?;
                    out.push_integer(id)?;
                    out.push_integer(total)?;
                    out.push_integer(peak)
                })?
                .register()
        })?,
        _ => panic!("invalid role"),
    }
    lua.eval_with::<()>(
        include_str!("../tests/native_workload.lua"),
        (role, args.next().unwrap(), args.next().unwrap()),
    )
}
