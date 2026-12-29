set -e
cd "$D"
for i in field split; do (
cd "$i"
python3 - "$i" <<'PY'
from pathlib import Path
import sys
p=Path('src/core/lvm/runtime/execute.rs')
s=p.read_text().replace('if !ltm::probe_set(l, object, key, value) {','''let done = if op == OP_SETFIELD {
                            ltm::probe_field(l, object, key, value)
                        } else {
                            ltm::probe_set(l, object, key, value)
                        };
                        if !done {''')
p.write_text(s)
p=Path('src/core/ltm.rs')
s=p.read_text()
a=s[s.index('#[inline(always)]\npub(super) unsafe fn probe_set'):s.index('pub(crate) unsafe fn luaV_set')]
b=a.replace('inline(always)','inline(never)').replace('probe_set','probe_field').replace('    unsafe {','''    if key.tt != (LUA_VSHRSTR | 64) {
        return unsafe { probe_set(l, obj, key, value) };
    }
    unsafe {''')
if sys.argv[1]=='field':
 a2=a.replace('luaH_pset(', 'luaH_pset::<false>(')
 b=b.replace('luaH_pset(', 'luaH_pset::<true>(')
 q=Path('src/core/ltable.rs')
 t=q.read_text().replace('fn luaH_pset(', 'fn luaH_pset<const SHORT: bool>(').replace('self.write_slot(key)','self.write_slot::<SHORT>(key)').replace('self.write_slot(k)','self.write_slot::<false>(k)').replace('fn write_slot(', 'fn write_slot<const SHORT: bool>(').replace('if node.key().raw_equal(key) {\n                    return WriteSlot::Occupied(pos);','''let stored = node.key();
                // Only the guarded SETFIELD path supplies an interned short key.
                let same = if SHORT && stored.tt == (LUA_VSHRSTR | 64) {
                    stored.gc_object() == key.gc_object()
                } else {
                    stored.raw_equal(key)
                };
                if same {
                    return WriteSlot::Occupied(pos);''')
 q.write_text(t)
else:
 a2=a
p.write_text(s.replace(a,a2+b))
PY
rustfmt --edition 2024 --config skip_children=true src/core/{ltm,ltable,lvm/runtime/execute}.rs
git diff --check; git diff >../$i.patch
cargo build --locked --release --no-default-features --features full --bin lua >../logs/$i 2>&1
cp target/release/lua ../bin/$i
) & done
wait
tail logs/{field,split}; size bin/*
