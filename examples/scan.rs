fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut files = 0;
    let mut tokens = 0;
    for name in std::env::args_os().skip(1) {
        let bytes = std::fs::read(&name)?;
        let stats = rs_lua::lex_stats(&bytes).map_err(|e| format!("{name:?} {e}"))?;
        tokens += stats.names + stats.symbols + stats.numbers + stats.strings;
        files += 1;
    }
    println!("Lexed {files} files, {tokens} tokens");
    Ok(())
}
