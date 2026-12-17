use rs_lua::luaU_undump;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let input = std::env::args_os()
        .nth(1)
        .ok_or("expected a stripped main chunk")?;
    let bytes = std::fs::read(input)?;
    let p = luaU_undump(&bytes).map_err(|e| format!("{e:?}"))?;
    if let Some(path) = std::env::args_os().nth(2) {
        std::fs::write(path, rs_lua::luaU_dump(&p))?;
    }
    let mut log = Vec::new();
    let result = p
        .trace_integer(|pc, word, r0| {
            log.push((pc, word, r0));
            print!("{pc} {word:08x}");
            if let Some(n) = r0 {
                print!(" R0={n}")
            }
            println!();
        })
        .map_err(|e| format!("{e:?}"))?;
    use rs_lua::Dispatch::*;
    for mode in [Decoded, Predict, DecodedPredict, CachedLoop] {
        let mut alt = vec![];
        let v = p
            .trace_with(mode, |pc, w, r| alt.push((pc, w, r)))
            .map_err(|e| format!("{e:?}"))?;
        assert_eq!(v, result);
        assert_eq!(alt, log);
    }
    println!("result 1 int {result}");
    Ok(())
}
