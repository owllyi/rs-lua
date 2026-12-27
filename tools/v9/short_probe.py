"""Diagnostic only. Reuse the read-side short-string search for occupied writes."""
import sys
from pathlib import Path
root=Path(sys.argv[1]).resolve()
if (root/'.git').exists() or root==Path(__file__).resolve().parents[2]:
    raise SystemExit('use a temporary export')
path=root/'src/core/ltable.rs'
source=path.read_text()
mark='        let key = key.normalize_key();\n        let slot = self.write_slot(key);'
assert source.count(mark)==1
path.write_text(source.replace(mark,'''        if key.tt == LUA_VSHRSTR | 64
            && let Some(slot) = self.findshort(key)
        {
            // SAFETY: findshort returns a live pointer into self.nodes.
            // Neither lookup nor pointer subtraction moves the allocation.
            let i = unsafe { slot.offset_from_unsigned(self.nodes) };
            self.write_node(alloc, i, value);
            count_vm!(ShortUpdate);
            return SetResult::Updated;
        }
'''+mark))
