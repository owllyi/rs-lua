"""V9.7: transform only a disposable source export."""
from pathlib import Path
import sys

_, directory, mode = sys.argv
root = Path(directory).resolve()
p = root / 'src/core/ltable.rs'
if mode not in ('inline', 'split') or (root/'.git').exists() or p.resolve().parent != root/'src/core':
    raise SystemExit('expected disposable export and inline/split')
s = p.read_text()
a = s.index('    #[inline(always)]\n    pub(super) fn luaH_pset')
b = s.index('        let slot = self.write_slot(key);', a)
c = s.index('            WriteSlot::Occupied(i) =>', b)
head = s[a:b].replace('inline(always)', 'inline(never)' if mode == 'split' else 'inline(always)')
s = s[:a] + head + '''        if let Some(i) = key.array_index()
            && i < self.asize()
        {
            if self.array_get(i).tt == LUA_TNIL && !self.no_newindex() {
                return SetResult::Miss;
            }
            self.write_array(alloc, i, value);
            return SetResult::Updated;
        }
        self.pset_hash(alloc, key, value)
    }

    #[inline(never)]
    fn pset_hash(&mut self, alloc: Allocator, key: TValue, value: TValue) -> SetResult {
        let slot = if key.tt == LUA_VSHRSTR | 64 {
            self.hash_slot::<true>(key)
        } else {
            self.hash_slot::<false>(key)
        };
        match slot {
''' + s[c:]
a = s.index('        if self.capacity() == 0', s.index('    fn write_slot('))
b = s.index('    fn write_array(', a)
part = s[a:b].replace('if node.key().raw_equal(key) {', '''let equal = if SHORT && node.keytt == LUA_VSHRSTR | 64 {
                    // SAFETY: both tags denote interned short strings.
                    unsafe { node.key.p == key.value.p }
                } else {
                    (!SHORT || node.keytt == LUA_VLNGSTR | 64) && node.key().raw_equal(key)
                };
                if equal {''')
s = s[:a] + '''        self.hash_slot::<false>(key)
    }

    #[inline(always)]
    fn hash_slot<const SHORT: bool>(&self, key: TValue) -> WriteSlot {
''' + part + '    #[inline(always)]\n' + s[b:]
p.write_text(s)
