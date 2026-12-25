"""Linux x86-64, Callgrind and GNU objdump. Arguments: luac V6."""
from collections import Counter
from pathlib import Path
import csv,re,subprocess,sys,tempfile
luac,*bins=sys.argv[1:]
from cg import sample
import hashlib,json
exe,=bins
meta=json.load(open('../v628/full/meta.json'))
assert hashlib.sha256(Path(exe).read_bytes()).hexdigest()==meta['hosts']['V6']
src=Path('../../../benchmarks/lua-suite/cases.lua').read_text()
with tempfile.TemporaryDirectory() as tmp,open('business.csv','w') as out:
    w=csv.writer(out,lineterminator='\n')
    w.writerow(['case','Ir','events_entry','normal_fetch','dispatch','normal_prefix_Ir_pct'])
    for name,g in meta['cases'].items():
        if g in ('stress','libraries'):continue
        rows=[]
        for n in (0,7):
            code=f"local case,reps='{name}',{n}\n"+src
            bc=subprocess.check_output([luac,'-s','-o','-','-'],input=code.encode())
            a,t,r=sample(exe,bc,Path(tmp)/'out')
            assert r.split()[:2]==subprocess.check_output([str(Path(luac).with_name('lua')),'-E','-'],input=bc).split()[:2]
            rows.append([t]+[a['luaV_execute',addr] for addr in (0xb8d40,0xb8e10,0xb8e35)])
        ir,e,f,d=[(y-x)/7 for x,y in zip(*rows)]
        assert min(ir,e,f,d)>0
        w.writerow([name,*[round(x,2) for x in (ir,e,f,d,1800*f/ir)]])
        out.flush()
