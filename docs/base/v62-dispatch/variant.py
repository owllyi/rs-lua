"""Factorial codegen probes. Write only to a disposable source copy."""
from pathlib import Path
import sys

dst = Path(sys.argv[1]).resolve()
mode = sys.argv[2]
if mode not in ("wide", "byte", "bothflags", "original") or dst == Path.cwd() or not (dst / "Cargo.toml").exists():
    raise ValueError("expected variant and separate Cargo checkout")
for path in map(Path, ("src/core/lvm/runtime/execute.rs", "src/lib.rs", "src/cli/lua.rs")):
    text = path.read_text()
    if mode in ("byte", "bothflags"):
        text = text.replace("CLI_INTERRUPT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false)",
                            "CLI_INTERRUPT: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0)")
        text = text.replace("CLI_INTERRUPT.store(true,", "CLI_INTERRUPT.store(1,").replace("CLI_INTERRUPT.store(false,", "CLI_INTERRUPT.store(0,")
        text = text.replace("CLI_INTERRUPT.swap(false, Relaxed)", "CLI_INTERRUPT.swap(0, Relaxed) != 0")
        text = text.replace("events | (pending as u8)", "events | pending").replace("if pending || events", "if pending != 0 || events")
        text = text.replace("                            pending,", "                            pending != 0,")
    if path.name == "execute.rs" and mode in ("wide", "bothflags"):
        at = text.rindex("                    _ => {\n                        save!();")
        text = text[:at] + """                    127 => {
                        // Experimental dispatch span anchor on an invalid opcode.
                        std::hint::black_box(op);
                        save!();
                        return Err(LUA_ERRRUN);
                    }
""" + text[at:]
    (dst / path).write_text(text)
