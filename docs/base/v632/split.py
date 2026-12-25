"""Linux x86-64, Callgrind and GNU objdump. Arguments: luac C V6."""
from collections import Counter
from pathlib import Path
import csv,re,subprocess,sys,tempfile
luac,*bins=sys.argv[1:]
from cg import sample
src=Path('../../../benchmarks/lua-suite/cases.lua').read_text()
with tempfile.TemporaryDirectory() as tmp,open('split.csv','w') as out:
    w=csv.writer(out,lineterminator='\n')
    w.writerow(['case','host','Ir','vm_self','rest','prefix','top_outside_vm'])
    for name in ['combat','pool','path','ast']:
        for host,exe in zip(['C','V6'],bins,strict=True):
            rows=[]
            for n in (0,7):
                code=f"local case,reps='{name}',{n}\n"+src
                bc=subprocess.check_output([luac,'-s','-o','-','-'],input=code.encode())
                a,t,r=sample(exe,bc,Path(tmp)/'out')
                assert r.split()[:2]==subprocess.check_output([bins[0],'-E','-'],input=bc).split()[:2]
                counts=Counter()
                for (fn,addr),v in a.items():counts[fn]+=v
                assert abs(sum(counts.values())-t)<1000
                rows.append((t,counts,a['luaV_execute',0xb8e10]))
            (s,x,p),(t,y,q)=rows
            y.subtract(x)
            vm=y.pop('luaV_execute')
            top=' '.join(f'{fn}:{round(k/7)}' for fn,k in y.most_common(6))
            w.writerow([name,host,round((t-s)/7),round(vm/7),round((t-s-vm)/7),round(18*(q-p)/7) if host=='V6' else '',top])
            out.flush()
