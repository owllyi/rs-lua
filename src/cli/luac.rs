//! Lua 5.5.1 compiler and disassembler. No input is executed.
use rs_lua::{BinaryChunk, ChunkError};
use std::{
    env,
    ffi::{OsStr, OsString},
    fs::File,
    io::{self, BufWriter, Read, Write},
    process::ExitCode,
};

const OUTPUT: &str = "luac.out";
const VERSION: &str = "Lua 5.5.1  Copyright (C) 1994-2026 Lua.org, PUC-Rio";

// Lua diagnostics include arbitrary filename and token bytes, including
// data that is not valid UTF-8. Preserve them up to the output boundary.
fn usage(program: &[u8], message: &[u8]) -> Vec<u8> {
    let options = format!(
        r#" [options] [filenames]
Available options are:
  -l       list (use -l -l for full listing)
  -o name  output to file 'name' (default is "{OUTPUT}")
  -p       parse only
  -s       strip debug information
  -v       show version information
  --       stop handling options
  -        stop handling options and process stdin"#
    );
    [message, b"\nusage: ", program, options.as_bytes()].concat()
}

fn cannot(action: &str, path: &OsStr, error: io::Error) -> Vec<u8> {
    let text = error.to_string();
    let reason = text.split(" (os error ").next().unwrap();
    [
        b"cannot ",
        action.as_bytes(),
        b" ",
        path.as_encoded_bytes(),
        b": ",
        reason.as_bytes(),
    ]
    .concat()
}

fn load(path: &OsString) -> Result<BinaryChunk, Vec<u8>> {
    let mut data = Vec::new();
    let name = if path == "-" {
        io::stdin()
            .lock()
            .read_to_end(&mut data)
            .map_err(|_| b"cannot read stdin".to_vec())?;
        b"=stdin".to_vec()
    } else {
        File::open(path)
            .map_err(|e| cannot("open", path, e))?
            .read_to_end(&mut data)
            .map_err(|_| [b"cannot read ", path.as_encoded_bytes()].concat())?;
        [b"@", path.as_encoded_bytes()].concat()
    };
    let bytes = BinaryChunk::file_payload(&data);
    let file = &name[1..];
    if bytes.first() == Some(&0x1b) {
        // Lua loads the first binary chunk from a file. Keep the library's
        // exact round-trip decoder strict about trailing data.
        let chunk = match BinaryChunk::decode(bytes) {
            Err(ChunkError::Invalid(end, "trailing bytes")) => BinaryChunk::decode(&bytes[..end]),
            result => result,
        };
        return chunk.map_err(|e| {
            [
                file,
                b": bad binary format (",
                e.binary_reason(bytes.len()).as_bytes(),
                b")",
            ]
            .concat()
        });
    }
    BinaryChunk::compile_luac(bytes, &name).map_err(|e| e.source_message(&name))
}

fn run(program: &[u8], mut args: env::ArgsOs) -> Result<(), Vec<u8>> {
    let argc = args.len();
    let mut listing = 0;
    let mut versions = 0;
    let mut dump = true;
    let mut strip = false;
    let mut output = OsString::from(OUTPUT);
    let mut files = vec![];
    while let Some(arg) = args.next() {
        match arg.as_encoded_bytes() {
            b"--" => {
                if versions != 0 {
                    versions += 1;
                }
                break;
            }
            b"-l" => listing += 1,
            b"-o" => {
                output = args
                    .next()
                    .filter(|s| {
                        !s.is_empty() && (s == "-" || !s.as_encoded_bytes().starts_with(b"-"))
                    })
                    .ok_or_else(|| usage(program, b"'-o' needs argument"))?;
            }
            b"-p" => dump = false,
            b"-s" => strip = true,
            b"-v" => versions += 1,
            [b'-', _, ..] => {
                let msg = [b"unrecognized option '", arg.as_encoded_bytes(), b"'"].concat();
                return Err(usage(program, &msg));
            }
            _ => {
                files.push(arg);
                break;
            }
        }
    }
    files.extend(args);
    let mut stdout = BufWriter::new(io::stdout().lock());
    let write_error = |e| cannot("write", OsStr::new("stdout"), e);
    if versions != 0 {
        writeln!(stdout, "{VERSION}")
            .and_then(|_| stdout.flush())
            .map_err(write_error)?;
        if versions == argc {
            return Ok(());
        }
    }
    if files.is_empty() && (listing > 0 || !dump) {
        files.push(OUTPUT.into());
        dump = false;
    }
    let Some((first, rest)) = files.split_first() else {
        return Err(usage(program, b"no input files given"));
    };
    let chunk = load(first)?
        .combine(rest.iter().map(load).collect::<Result<_, _>>()?)
        .map_err(|e| e.source_message(b"=(luac)"))?;
    if listing > 0 {
        chunk
            .list(&mut stdout, listing > 1)
            .map_err(|e| e.to_string().into_bytes())?;
        stdout.flush().map_err(write_error)?;
    }
    if dump {
        let bytes = chunk.encode_luac(strip);
        if output == "-" {
            stdout
                .write_all(&bytes)
                .and_then(|_| stdout.flush())
                .map_err(write_error)?;
        } else {
            File::create(&output)
                .map_err(|e| cannot("open", &output, e))?
                .write_all(&bytes)
                .map_err(|e| cannot("write", &output, e))?;
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    let mut args = env::args_os();
    let program = args
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "luac".into());
    let program = program.as_encoded_bytes();
    match run(program, args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            let message = message.split(|&b| b == 0).next().unwrap_or_default();
            let _ = io::stderr()
                .lock()
                .write_all(&[program, b": ", message, b"\n"].concat());
            ExitCode::FAILURE
        }
    }
}
