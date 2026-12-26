"""Independent full-VM instruction gate on the published P1.2 bytecode."""
import os,sys,subprocess as sp
from pathlib import Path
root,p=map(Path,sys.argv[1:3])
checks={}
for k in ['E7','E0','array','field','builtin','lua','E3','error','new']:
    for h in ('base',sys.argv[3]):
        samples=[]
        for n in (10000,20000):
            cg=root/'gate.cg'
            result=sp.check_output(['valgrind','--quiet','--tool=callgrind','--callgrind-out-file='+str(cg),root/(h+'-0'),p/(k+'.bin'),str(n)],timeout=90)
            if checks.setdefault((k,n),result)!=result:raise ValueError(k)
            samples.append(next(int(s.split()[1]) for s in cg.read_text().splitlines() if s.startswith('totals:')))
        print(k,h,(samples[1]-samples[0])/10000,flush=True)
