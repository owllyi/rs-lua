"""Generate isolated GETTABLE experiments from the untouched checkout."""
import sys
from pathlib import Path

dest = Path(sys.argv[1]).resolve()
mode = sys.argv[2]
assert dest != Path.cwd() and (dest / "Cargo.toml").exists()
assert mode in ("direct", "cold", "split", "control")
for file in ("ltm.rs", "ltable.rs", "lvm/runtime/execute.rs"):
    path = Path("src/core") / file
    s = path.read_text()
    if file == "ltm.rs" and mode in ("direct", "cold"):
        old = "    unsafe { probe(obj, |t| t.luaH_getint(key)) }"
        assert s.count(old) == 1
        s = s.replace(old, """    let table = obj.table().ok_or(Miss::NonTable)?;
    // SAFETY: live table read without allocation or reentry, as in probe.
    let v = unsafe { &*table }.luaH_getint(key);
    if v.tt == LUA_TNIL { Err(Miss::Table) } else { Ok(v) }""")
    if file == "ltable.rs" and mode == "cold":
        s = s.replace("    pub(crate) fn hash_integer", "    #[cold]\n    #[inline(never)]\n    pub(crate) fn hash_integer")
    if file.endswith("execute.rs") and mode == "split":
        i = s.index("                    OP_GETTABUP | OP_GETTABLE | OP_GETI")
        j = s.index("                    OP_SETTABUP |", i)
        s = s[:i] + """                    OP_GETTABLE => {
                        let object = read!(i.b());
                        let key = read!(i.c());
                        let value = match ltm::luaV_fastget(object, key) {
                            Ok(value) => value,
                            Err(miss) => protect!(ltm::luaV_finishget(l, object, key, miss)),
                        };
                        store!(i.a(), value);
                    }
""" + s[i:j].replace(" | OP_GETTABLE", "").replace("                            OP_GETTABLE => read!(c),\n", "").replace("                            OP_GETTABLE => ltm::luaV_fastget(object, key),\n", "") + s[j:]
    (dest / path).write_text(s)
