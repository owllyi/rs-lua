"""Generate an isolated lookup variant in a separate source copy."""
from pathlib import Path
import sys

dest = Path(sys.argv[1]).resolve()
if dest == Path.cwd() or not (dest / "Cargo.toml").exists():
    raise ValueError("expected separate Cargo workspace")
variant = sys.argv[2]
for name in ("ltm", "ltable"):
    path = Path("src/core") / (name + ".rs")
    source = path.read_text()
    if name == "ltm":
        if "M" in variant:
            source = source.replace("(*mt).index_method(event, key)", """// luaT_gettmbyobj does not consult fasttm absence flags.
            let method = (*mt).luaH_getshort(key);
            (method.tt != LUA_TNIL).then_some(method)""")
        if "I" in variant:
            i = source.index("    if let Some(k) = key.as_integer() {", source.index("unsafe fn luaV_fastget"))
            source = source[:i] + "    unsafe { probe(obj, |t| t.luaH_get(key)) }" + source[source.index("\n}", i):]
    elif "T" in variant:
        i = source.index("        if let Some(i) = k.array_index()", source.index("pub fn luaH_get(&self"))
        j = source.index("        if self.capacity()", i)
        source = source[:i] + """        if let Some(i) = k.as_integer() {
            return self.luaH_getint(i);
        }
        if k.tt == LUA_TNIL {
            return TValue::NIL;
        }
""" + source[j:]
    (dest / path).write_text(source)
