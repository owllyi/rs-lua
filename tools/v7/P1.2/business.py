"""Measure unmodified project workloads under Callgrind, separately from timing."""
from pathlib import Path
import subprocess as sp
import sys
from edges import edges
from report import totals

source = (Path(__file__).resolve().parents[3]/'benchmarks/lua-suite/cases.lua').read_text()
for case in ('ast','motion','behavior','combat','pool','orders','churn'):
    checks = {}
    for host, exe in zip(('C','V6'),sys.argv[1:], strict=True):
        samples = []
        for n in (7,14):
            name = f'{case}-{host}-{n}.cg'
            p = sp.run(['valgrind','--quiet','--tool=callgrind','--callgrind-out-file='+name,
                        exe,'-E','-'],input=f"local case,reps='{case}',{n}\n"+source,
                       capture_output=True,text=True,check=True,timeout=90)
            a,b,t = p.stdout.split()
            if checks.setdefault(n,(a,b)) != (a,b):
                raise ValueError(case)
            e = edges(name)
            samples.append([totals(name)['Ir']] + [sum(v for k,v in e.items()
                if k.split("'")[0] == key) for key in ('rs_invoke_c','_setjmp','rs_base_type','malloc')])
        print(case,host,*[b-a for a,b in zip(*samples)],flush=True)
