use rs_lua::rust_api::*;
fn main() -> Result<()> {
    let mut l = Lua::new()?;
    for src in [
        "local a=math.abs local s=0 for i=1,200000 do s=s+a(-i) end return s",
        "local c=utf8.codepoint local s=0 for i=1,200000 do s=s+c('A') end return s",
        "local c=string.rep local s=0 for i=1,200000 do s=s+#c('A',2) end return s",
        "local c=table.concat local t={'a','b'} local s=0 for i=1,200000 do s=s+#c(t) end return s",
    ] {
        let f = l.load(src)?;
        let t = std::time::Instant::now();
        let n = f.call::<i64>(&mut l, ())?;
        println!("{} {}", n, t.elapsed().as_nanos());
    }
    Ok(())
}
