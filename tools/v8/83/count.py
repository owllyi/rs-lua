"""Callgrind is independent of all timed runs."""
from pathlib import Path
import subprocess as sp
import sys
root=Path(sys.argv[1])
sys.path.insert(0,str(Path(__file__).resolve().parents[2]/'v7/P1.2'))
from edges import edges
from report import totals
source=(Path(__file__).resolve().parents[3]/'benchmarks/lua-suite/cases.lua').read_text()
checks={}
for k,n in ([('orders',7),('hot',7),('motion',7)] if '--control' in sys.argv else [('kind',10000),('ast',7)]):
    for h in ('base','cache','pre'):
        samples=[]
        for i in (n,2*n):
            code=(f'local f=type;local x;for i=1,{i} do x=f(i) end;print(x)' if k=='kind'
                  else f'local case,reps="{k}",{i}\n'+source)
            path=root/f'{h}-{k}-{i}.cg'
            p=sp.run(['valgrind','--quiet','--tool=callgrind','--callgrind-out-file='+str(path),
                      root/(h+('-7131' if k=='motion' else '-0')),'-E','-'],input=code,text=True,capture_output=True,check=True)
            check=p.stdout.split()[:1 if k=='kind' else 2]
            assert check and checks.setdefault((k,i),check)==check
            e=edges(path)
            samples.append([totals(path)['Ir']]+[sum(v for s,v in e.items() if name in s)
                for name in ('new_string::<true>','fill_string_cache','rs_base_type')])
        print(k,h,*[round((b-a)/n,2) for a,b in zip(*samples)],flush=True)
