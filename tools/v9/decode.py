"""Force a single x86-64 mask in a disposable export, retaining range checks."""
from pathlib import Path
import sys

root = Path(sys.argv[1]).resolve()
if (root / ".git").exists() or root == Path(__file__).resolve().parents[2]:
    raise SystemExit("expected a disposable export")
path = root / "src/core/lvm/runtime/execute.rs"
src = path.read_text()
key = "let op = i.op();"
assert src.count(key) == 1
path.write_text(src.replace(key, '''let mut index = i.0;
                // SAFETY: only modifies the declared u32 register and flags.
                // No memory access, stack use or assumptions about input.
                unsafe {
                    core::arch::asm!("and {0:e}, 127", inout(reg) index,
                        options(pure, nomem, nostack));
                }
                let op = index as u8;'''))
