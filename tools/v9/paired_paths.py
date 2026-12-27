"""Apply I, F or IF to a disposable source export for V9.6."""
from pathlib import Path
import sys

root = Path(sys.argv[1]).resolve()
mode = sys.argv[2]
if (root/'.git').exists() or root == Path(__file__).resolve().parents[2] or mode not in ('I','F','IF'):
    raise SystemExit('expected disposable export and I/F/IF')
vm = root/'src/core/lvm/runtime/execute.rs'
s = vm.read_text()
if 'I' in mode:
    old = 'check(a + 6 <= slots && a + 3 + stage.c() <= slots)?;'
    assert s.count(old)==1
    s = s.replace(old, '''// Both entry paths reach a validated TFORCALL in immutable code.
                            if events & validate::CHECKED != 0 {
                                check(a + 6 <= slots && a + 3 + stage.c() <= slots)?;
                            }''')
    old = '''stage = code.fetch(&(*p).code).ok_or(LUA_ERRRUN)?;
                            check(stage.op() == OP_TFORLOOP && stage.a() == a)?;'''
    assert s.count(old)==1
    s = s.replace(old, '''if events & validate::CHECKED != 0 {
                                stage = code.fetch(&(*p).code).ok_or(LUA_ERRRUN)?;
                                check(stage.op() == OP_TFORLOOP && stage.a() == a)?;
                            } else {
                                // SAFETY: validate::word proved this TFORCALL has a matching
                                // TFORLOOP. The immutable prototype is rooted across the call,
                                // the local PC is unchanged, and refresh checked the frame.
                                stage = code.fetch_present(&(*p).code);
                            }''')
if 'F' in mode:
    tab = root/'src/core/ltable.rs'
    t = tab.read_text()
    start = t.index('    fn findshort(')
    end = t.index('    // ltm.h checknoTM',start)
    part = t[start:end].replace('Option<*mut Node>', 'Option<(*mut Node, usize)>')
    part = part.replace('Some(slot)', 'Some((slot, i))').replace('|p| unsafe', '|(p, _)| unsafe')
    tab.write_text(t[:start]+part+'''    #[inline(never)]
    pub(super) fn update_field(&mut self, alloc: Allocator, key: TValue, v: TValue) -> bool {
        if key.tt == LUA_VSHRSTR | 64 && let Some((_, i)) = self.findshort(key) {
            self.write_node(alloc, i, v);
            count_vm!(ShortUpdate);
            return true;
        }
        false
    }
'''+t[end:])
    old = 'OP_SETTABUP | OP_SETTABLE | OP_SETI | OP_SETFIELD => {'
    assert s.count(old)==1
    s = s.replace(old, '''OP_SETFIELD => {
                        let object = read!(i.a());
                        let key = constant!(i.b());
                        let value = if i.0 & 0x8000 != 0 { constant!(i.c()) } else { read!(i.c()) };
                        let hit = if let Some(t) = object.table() {
                            (*t).update_field((*(*l).global).alloc, key, value)
                        } else { false };
                        if !hit && !ltm::probe_set(l, object, key, value) {
                            protect!(ltm::finish_set(l, object, key, value));
                        }
                    }
                    OP_SETTABUP | OP_SETTABLE | OP_SETI => {''')
vm.write_text(s)
