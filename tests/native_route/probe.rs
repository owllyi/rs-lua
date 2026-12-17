//! Linker instrumentation for the dual-interface build on Linux.
use rs_lua::rust_api::{Lua, Result};

unsafe extern "C" {
    fn guard_entries() -> usize;
}

fn entries() -> usize {
    // SAFETY: guard.c owns the counter. Only this thread runs the probe.
    unsafe { guard_entries() }
}

fn main() -> Result<()> {
    let mut lua = Lua::new()?;
    let f = lua.create_function(|_, n: i64| Ok(n + 1))?;
    lua.set_global("inc", f)?;
    let direct = lua.load("local n=0 for i=1,1000 do n=inc(n) end return n")?;
    let control = lua.load("return os.clock() >= 0")?;
    let math = lua.load(
        "math.randomseed(7,9) local n=math.random(1,1) return math.max(-1,math.abs(-41))+n",
    )?;
    let utf = lua.load(
        "local s=utf8.char(65,66)
         local n=0
         for _,v in utf8.codes(s) do n=n+v end
         return n+utf8.codepoint(s)",
    )?;
    // Build the metatables before counting. The comparator can reenter Lua
    // and, on demand, call an unmigrated function that must keep its guard.
    let nested = lua
        .load(
            "local foreign=false
         local m={__lt=function(a,b)
             if foreign then os.clock() end
             return a.n<b.n
         end}
         local a,b={n=3},{n=4}
         setmetatable(a,m)
         setmetatable(b,m)
         return function(flag)
             foreign=flag
             return math.min(a,b).n
         end",
        )?
        .call::<rs_lua::LuaFunction>(&mut lua, ())?;
    let text = lua.load(
        "local t=table.pack(3,1,2)
         table.sort(t, function(a,b) return a<b end)
         local s=table.concat(t, '')
         local out=''
         for v in string.gmatch(s, '.') do
             out=out..string.gsub(v, '.', function(x) return string.rep(x,2) end)
         end
         return out",
    )?;
    let more = lua.load(include_str!("strings_tables.lua"))?;
    let errors = [
        "return string.rep('a', {})",
        "return table.concat({{}})",
        "return table.sort({3,2,1},function() return math.abs({}) end)",
        "return string.gsub('abc','.',function() return utf8.char(-1) end)",
        "return math.abs({})",
        "return utf8.codepoint('\\255')",
        "return math.max()",
        "return utf8.char(-1)",
    ];
    let start = entries();
    assert_eq!(direct.call::<i64>(&mut lua, ())?, 1000);
    assert_eq!(entries(), start, "Rust callback entered a foreign guard");
    assert_eq!(math.call::<i64>(&mut lua, ())?, 42);
    assert_eq!(utf.call::<i64>(&mut lua, ())?, 196);
    assert_eq!(nested.call::<i64>(&mut lua, ())?, 3);
    assert_eq!(text.call::<String>(&mut lua, ())?, "112233");
    assert_eq!(more.call::<String>(&mut lua, ())?, "BABAAbc424974");
    for src in errors {
        let bad = lua.load(src)?;
        assert!(bad.call::<()>(&mut lua, ()).is_err());
        assert_eq!(math.call::<i64>(&mut lua, ())?, 42);
    }
    assert_eq!(entries(), start, "built-in entered a foreign guard");
    assert_eq!(nested.call::<i64>(&mut lua, true)?, 3);
    assert!(entries() > start, "nested foreign call lost its guard");
    let nested_end = entries();
    assert!(control.call::<bool>(&mut lua, ())?);
    assert!(
        entries() > nested_end,
        "control failed to exercise the C guard"
    );
    println!(
        "1000 Rust callbacks and direct built-ins, 0 guard entries, {} nested/control entries",
        entries() - start
    );
    // Protected calls below use C helpers, so run them outside the count.
    lua.load(include_str!("reentry.lua"))?
        .call::<()>(&mut lua, ())?;
    Ok(())
}
