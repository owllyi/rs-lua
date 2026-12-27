"""Disposable diagnostic source copies only. P deliberately excludes CLI interrupts."""
from pathlib import Path
import sys
root = Path(sys.argv[1]).resolve()
mode = sys.argv[2]
if root == Path(__file__).resolve().parents[2] or (root/'.git').exists() or mode not in ('P','R','PR'):
    raise SystemExit('use a clean unpacked copy and P, R or PR')
def patch(name,old,new):
    path=root/'src/core'/name
    s=path.read_text()
    if s.count(old)!=1:raise ValueError(old)
    path.write_text(s.replace(old,new))

if 'P' in mode:
    patch('lvm/runtime/execute.rs','let pending = crate::CLI_INTERRUPT.load(Relaxed);',
          'let pending = false; // diagnostic only, never ship')
if 'R' in mode:
    patch('ldo.rs','let copy = source.is_some() && wanted != 0;', '''
        // The existing can_replace guard still precedes this handoff.
        if wanted == 1 {
            if let Some(src) = source {
                StackValue::move_value(dest,src);
            } else {
                (*dest).set_nil();
            }
            return Ok(Returned::commit(l,ci,dest.add(1)));
        }
        let copy = source.is_some() && wanted != 0;''')
