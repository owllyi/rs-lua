from pathlib import Path
import os,sys,random,csv,subprocess,tempfile,hashlib,json
from collections import Counter
sys.path.insert(0,'../v632')
from cg import sample
src,c,v,b=sys.argv[1:]
hosts=dict(C=c,V6=v,B=b,repeat=v)
for k in ['C','V6']:
    assert hashlib.sha256(Path(hosts[k]).read_bytes()).hexdigest()==json.load(open('../v628/full/meta.json'))['hosts'][k]
suite=Path('../../../benchmarks/lua-suite/cases.lua').read_text()
numeric=suite.replace('for i,u in ipairs(units) do','for i=1,128 do local u=units[i]').replace('for _,y in ipairs{x+32,x-32,x+1,x-1} do','local neighbors={x+32,x-32,x+1,x-1} for k=1,4 do local y=neighbors[k]')
tests=['numeric','echo','synthetic','indexed','builtin','combat','combat_num','path','path_num']
def build(k,n):
    case=k.split('_')[0]
    if case in ('combat','path'):
        code=f"local case,reps='{case}',{n}\n"+(numeric if k.endswith('_num') else suite)
    else:
        loop='for j=1,256 do' if k=='numeric' else 'for j,y in it,t,0 do'
        it='ipairs(t)' if k in ('numeric','builtin') else f"assert(package.loadlib('./probe.so','{k}'))"
        code=f"""
local t={{}}
for i=1,256 do t[i]=i end
local it={it}
local s=0
local start=os.clock()
for r=1,{n} do {loop} s=s+1 end end
local dt=os.clock()-start
assert(s==256*{n})
print(s,0,dt)
"""
    return subprocess.check_output([src+'/luac','-s','-o','-','-'],input=code.encode())
rng=random.Random(636)
with tempfile.TemporaryDirectory() as tmp:
    subprocess.run(['cc','-O2','-shared','-fPIC','-I'+src,'probe.c','-o',tmp+'/probe.so'],check=True)
    root=Path.cwd()
    os.chdir(tmp)
    check={}
    def parse(k,n,r):
        x,y,t=r.split()
        assert check.setdefault((k.split('_')[0],n),(x,y))==(x,y)
        return float(t)
    with open(root/'time.csv','w') as f:
        w=csv.writer(f,lineterminator='\n')
        w.writerow(['case','cpu','round','host','n','seconds'])
        cases={k:40 if k.startswith('combat') else 24 if k.startswith('path') else 1200 for k in tests}
        bc={k:build(k,n) for k,n in cases.items()}
        for i in range(10):
            for cpu in (2,3):
                os.sched_setaffinity(0,{cpu})
                for k in rng.sample(tests,len(tests)):
                    for h in rng.sample(list(hosts),4):
                        r=subprocess.check_output([hosts[h],'-E','-'],input=bc[k])
                        w.writerow([k,cpu,i,h,cases[k],parse(k,cases[k],r)])
                f.flush()
    with open(root/'ir.csv','w') as f:
        w=csv.writer(f,lineterminator='\n')
        w.writerow(['case','host','total','VM','prepare','return','guard','other'])
        for k in tests:
            micro=k in tests[:5]
            for h in ['C','V6']:
                rows=[]
                for n in ((1,41) if micro else (0,7)):
                    a,t,r=sample(hosts[h],build(k,n),Path(tmp)/'cg')
                    parse(k,n,r)
                    counts=Counter()
                    for (fn,addr),x in a.items():counts[fn]+=x
                    assert abs(sum(counts.values())-t)<1000
                    rows.append((counts,t))
                (x,s),(y,t)=rows
                y.subtract(x)
                parts=[sum(y[z] for z in group.split()) for group in ['luaV_execute','luaD_call luaD_precall checked_entry resolve_other','luaD_poscall poscall','rs_invoke_c __sigsetjmp _setjmp']]
                w.writerow([k,h,*[round(q/(10240 if micro else 7),2) for q in [t-s,*parts,t-s-sum(parts)]]])
                f.flush()
