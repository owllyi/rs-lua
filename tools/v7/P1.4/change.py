"""Modify only the disposable source export. Counted builds never enter timing."""
from pathlib import Path
import sys

mode = sys.argv[1]
base = Path('src/core')
if not Path('../gcc').is_symlink() or Path('.git').exists():
    raise ValueError('expected isolated export')


def edit(file, old, new):
    p = base/file
    s = p.read_text()
    if s.count(old) != 1:
        raise ValueError((file, old))
    p.write_text(s.replace(old, new))


original = '''struct Node {
    value: Value,
    tt: u8,
    keytt: u8,
    link: u32,
    key: Value,
}'''
compact = '''struct Node {
    key: Value,
    keytt: u8,
    tt: u8,
    link: u32,
    value: Value,
}'''
if mode.startswith('compact'):
    edit('ltable.rs', original, compact)
elif mode == 'original-count':
    edit('ltable.rs', compact, original)
if mode != 'original-count':
    sys.exit()

with (base/'ltable.rs').open('a') as f:
    f.write('''
pub(crate) fn layout_probe() {
    use std::mem::offset_of;
    eprintln!("layout {} {} {} {} {} {} {} {} {} {}",
        size_of::<super::lstate::CallInfo>(),size_of::<crate::defs::lobject::StackValue>(),
        size_of::<TValue>(),size_of::<Table>(),size_of::<Node>(),
        offset_of!(Node,key),offset_of!(Node,keytt),offset_of!(Node,link),
        offset_of!(Node,value),offset_of!(Node,tt));
}
''')
with (base/'lmem.rs').open('a') as f:
    f.write('''
use std::sync::atomic::{AtomicUsize,Ordering::Relaxed};
pub(crate) static PROBE: [AtomicUsize;8] = [const {AtomicUsize::new(0)};8];
pub(crate) fn bump(i:usize,v:usize) { PROBE[i].fetch_add(v,Relaxed); }
pub(crate) fn snapshot(live:usize) {
    super::ltable::layout_probe();
    eprintln!("snapshot {} {:?}",live,PROBE.each_ref().map(|x|x.swap(0,Relaxed)));
    PROBE[1].store(live,Relaxed);
}
''')
edit('lmem.rs','(*self.0).live = self.bytes() - old + new;', '''(*self.0).live = self.bytes() - old + new;
            bump(0,new.saturating_sub(old));
            PROBE[1].fetch_max(self.bytes(),Relaxed);''')
edit('lgc/control.rs','Kilobytes => return ((*g).alloc.bytes() >> 10) as i32,',
     '''Kilobytes => {crate::core::lmem::snapshot((*g).alloc.bytes());
                    return ((*g).alloc.bytes() >> 10) as i32},''')
edit('ltable/runtime.rs','p.write(Table::empty());',
     'crate::core::lmem::bump(2,1); p.write(Table::empty());')
edit('lgc/sweep.rs','LUA_TTABLE => Table::free(o.cast(), a),',
     'LUA_TTABLE => {crate::core::lmem::bump(3,1); Table::free(o.cast(), a)},')
edit('lgc/weak.rs','        mark(l, mt.cast());','''        crate::core::lmem::bump(4,1);
        crate::core::lmem::bump(5,array+nodes);
        mark(l, mt.cast());''')
edit('lgc.rs','        let old = (*o).marked & AGE;\n        if old == 6',
     '        crate::core::lmem::bump(6,1);\n        let old = (*o).marked & AGE;\n        if old == 6')
edit('lgc.rs','        if (*owner).marked & BLACK == 0 || v.tt',
     '        crate::core::lmem::bump(7,1);\n            if (*owner).marked & BLACK == 0 || v.tt')
