"""Replay trusted local captures with an address-independent VM section."""
import os, subprocess as sp, tarfile, tempfile
from pathlib import Path

root = Path(os.environ['D'])
lld = Path(sp.check_output(['rustc','--print','sysroot'],text=True).strip())/'lib/rustlib/x86_64-unknown-linux-gnu/bin/rust-lld'
for h in ('base','cache'):
    with tempfile.TemporaryDirectory(dir=root) as tmp:
        with tarfile.open(root/f'{h}.tar.gz') as tar:
            tar.extractall(tmp,filter='data')
        work = Path(tmp)/h
        others = None
        for phase in (16,48):
            (work/'vm.ld').write_text('SECTIONS { .vm : ALIGN(4096) { . += %d; KEEP(*(.text.*12luaV_execute)) . = ALIGN(4096); } } INSERT BEFORE .text;' % phase)
            sp.run([lld,'-flavor','gnu','@response.txt','-T','vm.ld'],cwd=work,check=True)
            exe = root/f'{h}-rel{phase}'
            (work/'lua').replace(exe)
            lines = sp.check_output(['nm','-SC',exe],text=True).splitlines()
            entry, = [l for l in lines if l.endswith('::luaV_execute')]
            rest = [l for l in lines if l!=entry and (' t ' in l or ' T ' in l)]
            print(exe.name,entry,len(rest))
            if int(entry.split()[0],16)%4096 != phase or (others is not None and others!=rest):
                raise ValueError(exe)
            others = rest
