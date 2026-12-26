"""Apply only inside the disposable VM export."""
from pathlib import Path
if Path('.git').exists() or not Path('../gcc').is_symlink():
    raise ValueError('expected isolated export')
def edit(path, old, new):
    p=Path('src/core')/path
    s=p.read_text()
    if s.count(old)!=1:
        raise ValueError(path)
    p.write_text(s.replace(old,new))

edit('lvm/runtime/execute.rs','if events | (pending as u8) != 0 {','if pending || events != 0 {')
edit('lobject.rs','''let (Some(a), Some(b)) = (x.number(), y.number()) else {''','''let Some(a) = x.number() else {
        return Ok(None);
    };
    let Some(b) = y.number() else {''')
