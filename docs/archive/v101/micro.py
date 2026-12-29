import csv,os,hashlib,statistics,random,subprocess,json,sys
from pathlib import Path
from workloads import cases
A=Path.cwd(); dest=A/'data/micro'
dest.mkdir()
programs={'C':Path(os.environ['LUA_SRC'])/'lua','main':os.environ['B'],'repeat':os.environ['B'],**{x:A/'bin'/x for x in ['base','combo']},**{x:A/'bin/switch' for x in ['off','on']}}
def invoke(role,case,n):
    setup,body,unit,limit=cases[case]
    code=f'''local function trial(n,measure)
    {setup}
    local x=0
    collectgarbage("collect")
    local clock=os.clock
    local start=clock()
    for i=1,n do {body} end
    local elapsed=clock()-start
    return x,elapsed
    end
    local w=trial(23,false)
    local x,t=trial({n},true)
    print(w,x,string.format("%.9f",t))'''
    p=subprocess.run([programs[role],'-E','-'],text=True,input=code,cwd=A/'tmp',capture_output=True,timeout=10,
                     env={**os.environ,'ROUTES':role})
    if p.returncode or p.stderr or len(p.stdout.split())!=3:
        raise ValueError((case,role,n,p.stdout,p.stderr))
    warm,val,sec=p.stdout.split()
    return (warm,val),float(sec)
def route(case):
    return list(programs)
cases={k:cases[k] for k in "control.lua_call base.tonumber base.toint base.setmetatable base.getmetatable base.rawlen base.rawget base.rawset base.rawequal base.select math.abs math.max math.min math.maxfloat math.maxmixed math.maxthree math.floor math.type string.byte string.sub".split()}
counts={}; expected={}; cpus=[2,3]; rounds=8
os.sched_setaffinity(0,{cpus[0]})
for case in cases:
    nn=400
    _,sec=invoke('C',case,nn)
    if sec<.0002:
        nn=8000
        _,sec=invoke('C',case,nn)
    counts[case]=min(cases[case][3],max(20,round(nn*0.009/max(sec,1e-6))))
print('calibrated',len(counts),flush=True)
(dest/'meta.json').write_text(json.dumps(dict(programs={k:hashlib.sha256(Path(v).read_bytes()).hexdigest() for k,v in programs.items()},cpus=cpus,rounds=rounds,counts=counts,cases=cases,seed=8701),indent=2))
with (dest/'time.csv').open('w') as f:
    w=csv.writer(f)
    w.writerow('batch cpu round case role count per_iteration warm checksum ns_per_iteration'.split())
    for b,cpu in enumerate(cpus):
        os.sched_setaffinity(0,{cpu});r=random.Random(8701+b)
        for j in range(rounds):
            for case in r.sample(list(counts),len(counts)):
                n=counts[case]
                for role in r.sample(route(case),len(route(case))):
                    val,t=invoke(role,case,n)
                    if t<=0 or expected.setdefault(case,val)!=val: raise ValueError((case,role,n,val,t,expected[case]))
                    w.writerow((b,cpu,j,case,role,n,cases[case][2],*val,round(t*1e9/n,5)))
                f.flush()
            print('batch',b,'round',j+1,flush=True)
