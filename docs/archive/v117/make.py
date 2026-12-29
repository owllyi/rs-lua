import subprocess,sys
from pathlib import Path
role=sys.argv[1]
p=Path('src/core/ltable.rs')
s=p.read_text()
if role!='array':
 subprocess.run(['git','apply','--exclude=src/core/ltable.rs','../field.patch'],check=True)
 q=Path('src/core/ltm.rs')
 q.write_text(q.read_text().replace('luaH_pset::<false>','luaH_pset').replace('luaH_pset::<true>','pset_short'))
 a=s.index('    fn write_slot(')
 b=s.index('    fn write_array(',a)
 block=s[s.index('        if self.capacity() == 0',a):b]
 block=block.replace('if node.key().raw_equal(key) {','''let stored = node.key();
                let same = if stored.tt == (LUA_VSHRSTR | 64) {
                    stored.gc_object() == key.gc_object()
                } else {
                    stored.raw_equal(key)
                };
                if same {''')
 # Retain the non-generic write_slot for all other accesses.
 s=s[:b]+'''    #[inline(always)]
    fn short_slot(&self, key: TValue) -> WriteSlot {
        debug_assert_eq!(key.tt, LUA_VSHRSTR | 64);
'''+block+s[b:]
 s=s.replace('let slot = self.write_slot(key);\n        match slot {','''let slot = self.write_slot(key);
        self.commit_probe(alloc, key, value, slot)
    }

    #[inline(always)]
    pub(super) fn pset_short(&mut self, alloc: Allocator, key: TValue, value: TValue) -> SetResult {
        let slot = self.short_slot(key);
        self.commit_probe(alloc, key, value, slot)
    }

    #[inline(always)]
    fn commit_probe(&mut self, alloc: Allocator, key: TValue, value: TValue, slot: WriteSlot) -> SetResult {
        match slot {''')
if role!='isolated':
 s=s.replace('let slot = self.write_slot(key);','''if let Some(i) = key.array_index() && i < self.asize() {
            count_vm!(WriteArrayProbe);
            if self.array_get(i).tt == LUA_TNIL && !self.no_newindex() {
                return SetResult::Miss;
            }
            self.write_array(alloc, i, value);
            return SetResult::Updated;
        }
        let slot = self.hash_slot(key);''')
 s=s.replace('return WriteSlot::Array(i);\n        }','''return WriteSlot::Array(i);
        }
        self.hash_slot(key)
    }

    fn hash_slot(&self, key: TValue) -> WriteSlot {''')
p.write_text(s)
