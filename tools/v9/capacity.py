"""Patch a disposable source copy only. Counts capacity, never constructs a reference."""
from pathlib import Path
import sys

root = Path(sys.argv[1]).resolve()
if root == Path(__file__).resolve().parents[2] or (root / ".git").exists():
    raise SystemExit("Use a disposable copy without .git")
path = root / 'src/core/lvm/runtime/execute.rs'
source = path.read_text()
anchor = '                let op = i.op();'
assert source.count(anchor) == 1 and 'V9_COUNT' not in source
path.write_text(source.replace(anchor, anchor + '''
                // Current committed frame after polling, excluding EXTRA_STACK.
                let room = (*l).stack_last.ptr.offset_from((*ci).func.ptr.add(1));
                V9_COUNT.with(|c| {
                    let mut a = c.0.get();
                    a[usize::from(room >= 256)] += 1;
                    c.0.set(a);
                });
''') + '''
struct Counts(std::cell::Cell<[u64; 2]>);
impl Drop for Counts {
    fn drop(&mut self) {
        let [short, fits] = self.0.get();
        eprintln!("capacity {short} {fits}");
    }
}
thread_local! {
    static V9_COUNT: Counts = const { Counts(std::cell::Cell::new([0; 2])) };
}
''')
