"""Generate an isolated A, B or AB export from the same reference source."""
from pathlib import Path
import subprocess as sp,sys
d=Path(sys.argv[1]).resolve()
variant=sys.argv[2]
assert variant in ['A','B','AB']
if (d/'.git').exists() or not (d/'base').is_file():raise SystemExit('R0 export required')
for name in ['lvm/runtime/execute','lvm/runtime/code','ltm','ltable']:
    p='src/core/'+name+'.rs'
    (d/p).write_bytes(sp.check_output(['git','show','79da01f:'+p]))
if 'A' in variant:
    sp.run([sys.executable,Path('tools/v8/r1/issue.py').resolve()],cwd=d,check=True)
e=d/'src/core/lvm/runtime/execute.rs'
s=e.read_text()
if 'B' in variant:
    import operands
    s=operands.apply(d,s)
if 'A' in variant:
    start=s.index('            loop {',s.index('let mut events ='))
    end=s.rindex('\n        }\n    }\n}')
    body=s[start:end]
    assert body.count('if events & validate::CHECKED != 0 {')==1
    fast=body.replace('if events & validate::CHECKED != 0 {','if false {')
    # The program's publication mode cannot change within this frame.
    # Polling and per-instruction fetch guards are unchanged, even after hooks.
    s=s[:start]+'            if events == 0 {\n'+fast+'\n            } else {\n'+body+'\n            }'+s[end:]
e.write_text(s)
