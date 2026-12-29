set -e
cd "$D"
for i in call frame resume combo; do (
cd "$i"
if [[ $i == call || $i == combo ]]; then git apply ../call.patch; fi
python3 - "$i" <<'PY'
from pathlib import Path
import sys
if sys.argv[1] in ['frame','combo']:
 p=Path('src/core/ldo.rs')
 s=p.read_text()
 a=s.index('            let mut top = (*l).top.ptr;',s.index('unsafe fn install('))
 b=s.index('            count_vm!(LuaFrame)',a)
 s=s[:a]+'''            let limit = base.add(p.params as usize);
            if (*l).top.ptr < limit {
                fill_missing(l, limit);
            }
'''+s[b:]
 p.write_text(s.replace('struct Target {','''// The installed frame owns all slots up to limit. No allocation or hooks.
#[inline(never)]
unsafe fn fill_missing(l: *mut lua_State, limit: StkId) {
    unsafe {
        let mut top = (*l).top.ptr;
        while top < limit {
            (*top).set_nil();
            top = top.add(1);
        }
        (*l).top.ptr = top;
    }
}

struct Target {'''))
if sys.argv[1] in ['resume','combo']:
 p=Path('src/core/lvm/runtime/code.rs')
 s=p.read_text()
 p.write_text(s.replace('    #[inline]\n    pub fn enter(','''    #[inline(never)]
    pub(super) fn rebind(words: &'a [Instruction], saved: SavedPc) -> Option<Self> {
        Self::bind::<true>(words, saved)
    }

    #[inline]
    pub fn enter('''))
 p=Path('src/core/lvm/runtime/execute.rs')
 s=p.read_text()
 assert s.count('Code::enter(&(*p).code, (*ci).state.lua.savedpc)')==1
 p.write_text(s.replace('Code::enter(&(*p).code, (*ci).state.lua.savedpc)','Code::rebind(&(*p).code, (*ci).state.lua.savedpc)'))
PY
rustfmt --edition 2024 --config skip_children=true src/core/{ldo,lvm/runtime/code,lvm/runtime/execute}.rs
git diff --check; git diff >../$i-final.patch
cargo build --release --locked --no-default-features --features full --bin lua >../logs/$i 2>&1
cp target/release/lua ../bin/$i
) & done
wait
sha256sum bin/*; size bin/*
