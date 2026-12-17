use rs_lua::BinaryChunk;
use std::fs;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() != 4 {
        return Err("expected input, stripped input, output and stripped output".into());
    }
    let full = fs::read(&args[0])?;
    let small = fs::read(&args[1])?;
    let p = BinaryChunk::decode(&full).map_err(|e| format!("{e:?}"))?;
    let q = BinaryChunk::decode(&small).map_err(|e| format!("{e:?}"))?;
    fs::write(&args[2], p.encode(false))?;
    fs::write(&args[3], p.encode(true))?;
    if q.encode(false) != small || q.encode(true) != small {
        return Err("stripped input did not survive reencoding".into());
    }
    let counts = p.opcode_counts();
    assert_eq!(counts, q.opcode_counts());
    for (op, n) in counts.iter().enumerate() {
        if *n != 0 {
            print!("{op} ")
        }
    }
    println!();
    Ok(())
}
