"""Short-key hit experiment in a fresh exported baseline. Keep all misses generic."""
from pathlib import Path
if Path('.git').exists() or not Path('../gcc').is_symlink():
    raise ValueError('expected isolated export')
p=Path('src/core/ltable.rs')
s=p.read_text()
def edit(old,new):
    global s
    if s.count(old)!=1:raise ValueError(old)
    s=s.replace(old,new)
edit('fn findshort(&self, key: TValue) -> Option<*mut Node>', 'fn findshort(&self, key: TValue) -> Option<usize>')
edit('count_vm!(ShortHit);\n                    return Some(slot);','count_vm!(ShortHit);\n                    return Some(i);')
edit('self.findshort(key)\n            .map_or(TValue::NIL, |p| unsafe { (*p).val() })','self.findshort(key).map_or(TValue::NIL, |i| self.node(i).val())')
prefix='pub(super) fn luaH_pset(&mut self, alloc: Allocator, key: TValue, value: TValue) -> SetResult {'
edit(prefix,prefix+'''
        if key.tt == (LUA_VSHRSTR | 64)
            && let Some(i) = self.findshort(key)
        {
            self.write_node(alloc, i, value);
            count_vm!(ShortUpdate);
            return SetResult::Updated;
        }''')
p.write_text(s)
