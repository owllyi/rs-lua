use rs_lua::BinaryChunk;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let mut chunk = || -> Result<BinaryChunk, Box<dyn std::error::Error>> {
        let path = args.next().ok_or("expected two binary chunks")?;
        Ok(BinaryChunk::decode(&std::fs::read(path)?).map_err(|e| format!("{e:?}"))?)
    };
    let reference = chunk()?;
    for row in reference.compare_prototypes(&chunk()?) {
        println!("{row}")
    }
    Ok(())
}
