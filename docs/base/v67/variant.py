"""Run at repository root against the disposable, formatted V66 trial."""
from pathlib import Path
import sys
dst=Path(sys.argv[1]).resolve()
if dst==Path.cwd() or not (dst/"Cargo.toml").exists():
    raise ValueError("need isolated copy")
p=Path("src/core/ltable.rs")
src=p.read_text()
marker="    pub(super) fn luaH_pset("
assert src.count(marker)==1
if sys.argv[2]=="inline":
    src=src.replace(marker,"    #[inline(always)]\n"+marker)
elif sys.argv[2] in ("array","fused"):
    src=src.replace(marker,"""    #[inline(always)]
    pub(super) fn luaH_pset(&mut self, alloc: Allocator, key: TValue, value: TValue) -> SetResult {
        // Same array semantics as generic lookup. Non-integer keys,
        // including integral floats, still pass through normalization.
        if let Some(i) = key.array_index()
            && i < self.asize()
        {
            if self.array_get(i).tt != LUA_TNIL || self.no_newindex() {
                self.write_array(alloc, i, value);
                return SetResult::Updated;
            }
            return SetResult::Miss;
        }
        self.generic_set(alloc, key, value)
    }

    #[inline(never)]
    fn generic_set(""")
else:
    raise ValueError(sys.argv[2])
if sys.argv[2]=="fused":
    src=src.replace("    fn write_array(", "    #[inline(always)]\n    fn write_array(")
(dst/p).write_text(src)
