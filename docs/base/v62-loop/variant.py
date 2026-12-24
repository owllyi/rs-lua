"""Apply independent loop variants to a separate copy of the base tree."""
from pathlib import Path
import sys

dst = Path(sys.argv[1]).resolve()
mode = sys.argv[2]
if dst == Path.cwd() or not (dst / "Cargo.toml").exists() or mode not in ("lazy","outline","pair","base"):
    raise ValueError("expected variant and disposable Cargo checkout")
root = Path("src/core/lvm/runtime")
path = root / "execute.rs"
s = path.read_text()
if mode in ("lazy","pair"):
    a = s.index("                    OP_FORLOOP => {")
    b = s.index("                    OP_FORPREP =>", a)
    body = s[a:b].replace("                        let counter = read!(a);\n", "")
    body = body.replace("                        let index = read!(a + 2);\n", "")
    body = body.replace("counter\n", "read!(a)\n").replace("index.as_integer()", "read!(a + 2).as_integer()")
    body = body.replace("float_loop(counter, step, index)", "float_loop(read!(a), step, read!(a + 2))")
    s = s[:a] + body + s[b:]
(dst / path).write_text(s)
path = root / "numeric.rs"
s = path.read_text()
if mode in ("outline","pair"):
    s = s.replace("pub(super) fn float_loop(", "#[inline(never)]\npub(super) fn float_loop(")
(dst / path).write_text(s)
