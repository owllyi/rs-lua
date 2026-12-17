use rs_lua::BinaryChunk;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let path = args.next().ok_or("expected input")?;
    let full = args.next().ok_or("expected full chunk path")?;
    let stripped = args.next().ok_or("expected stripped chunk path")?;
    let bytes = std::fs::read(&path)?;
    // File input accepts a BOM and a special first line. Buffer input does not.
    let src = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes);
    let src = if src.first() == Some(&b'#') {
        src.iter()
            .position(|&c| c == b'\n')
            .map_or(&b"\n"[..], |i| &src[i..])
    } else {
        src
    };
    let chunk = BinaryChunk::compile(src, format!("@{path}").as_bytes())?;
    std::fs::write(full, chunk.encode(false))?;
    std::fs::write(stripped, chunk.encode(true))?;
    Ok(())
}
