"""Measure separately from suite timing. Requires P1.2 bytecode and Valgrind."""
import os
from pathlib import Path
import subprocess as sp
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'P1.2'))
from report import totals
from hot import profile

root, chunks = map(Path, sys.argv[1:])
os.sched_setaffinity(0, {1})
print('cell case Ir Dr Dw Bc Bi stack_refs calls jump_sites')
for cell in ('00','10','01','11'):
    exe = root / (cell+'-0')
    asm = sp.check_output(['objdump','-d','--no-show-raw-insn',exe], text=True)
    ops = {int(a,16):b.strip() for line in asm.splitlines() if ':' in line
           for a,b in [line.split(':',1)] if a.strip() and all(x in '0123456789abcdef' for x in a.strip())}
    for case in ('E0','E1','E3','E7','add8','array','field','lua','builtin'):
        files = []
        for n in (10000, 20000):
            path = root / f'{case}-{cell}-{n}.cg'
            args = [exe, chunks/(case+'.bin'),str(n)]
            out = sp.check_output(['valgrind','--quiet','--tool=callgrind','--cache-sim=yes',
                                   '--branch-sim=yes','--dump-instr=yes',
                                   '--callgrind-out-file='+str(path), *args], stderr=sp.PIPE)
            if out != sp.check_output([root/'00-0',*args[1:]]):
                raise ValueError(args)
            files.append(path)
        a,b = map(totals,files)
        first,second = map(profile,files)
        diff = second-first
        hot = [(ops[k],v/10000) for k,v in diff.items() if v >= 5000]
        print(cell,case,*(round((b[k]-a[k])/10000,2) for k in ('Ir','Dr','Dw','Bc','Bi')),
              sum(v for op,v in hot if '(%rsp' in op and not op.startswith('lea')),
              sum(v for op,v in hot if op.startswith('call')),
              sum(1 for op,v in hot if op.startswith('jmp') and '*' in op),flush=True)
