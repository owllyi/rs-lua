"""One opt-in image with one target per workload, plus negative controls."""
from pathlib import Path
import hashlib,json,csv,random,os,subprocess,statistics as st
from workloads import cases,add
A=Path.cwd()
out=A/'data/local'
assert not out.exists()
out.mkdir()
exes={'C':os.environ['C'],'main':os.environ['B'],'off':A/'bin/lua-local','repeat':A/'bin/lua-local','on':A/'bin/lua-local'}
def lua(role,script,source=None):
    p=subprocess.run([exes[role],'-E',script],cwd=A/'lab',input=source,capture_output=True,env={**os.environ,'RS_LUA_LOCAL':'on' if role=='on' else 'off'},timeout=35)
    assert not p.returncode and not p.stderr,(role,script,p.stderr[-300:])
    return p.stdout
with open(out/'checks.csv','w') as f:
    w=csv.writer(f);w.writerow(['script','role','bytes','sha256','matches'])
    for file in ['fixtures/local.lua','fixtures/diff.lua','fixtures/edge.lua','lab/tests/package_search.lua','lab/tests/table_borders.lua','lab/tests/vm_nested_debug.lua']:
        for role in ('C','main','off','on'):
            raw=lua(role,A/file)
            if role=='C': ref=raw
            assert raw==ref,(role,file)
            w.writerow([file,role,len(raw),hashlib.sha256(raw).hexdigest(),raw==ref])
        print(file,'matches',len(raw.splitlines()),raw[:23],flush=True)
selected=['table.move64','table.move512','table.sort64','table.self64','table.meta64','table.refs64','package.require_hit','package.preload','package.long','debug.gethook','debug.thread','control.lua_call']
a64='local f=table.move local t,u=table.create(64),table.create(64) for k=1,64 do t[k]=k end '
add('table','self64',a64,'f(t,1,64,1,t); x=x+t[i%64+1]',64)
add('table','meta64',a64+'setmetatable(u,{})','f(t,1,64,1,u);x=x+u[i%64+1]',64)
add('table','refs64','local f=table.move local t,u=table.create(64),table.create(64) for k=1,64 do t[k]={k} end','f(t,1,64,1,u);x=x+u[i%64+1][1]',64)
add('package','long','local f=require local k=("name"):rep(24) package.loaded[k]=17','x=x+f(k)')
add('debug','thread','local f=debug.gethook local co=coroutine.running()','x=x+(f(co)==nil and 1 or 0)')
def run(role,c,n):
    start,body,_,_=cases[c]
    txt=f"""local function trial(n)
    {start}
    local x=0;collectgarbage('collect'); local clock=os.clock
    local begin=clock()
    for i=1,n do {body} end
    return x,clock()-begin end
    local warm=trial(23)
    local x,t=trial({n})
    print(warm,x,string.format('%.9f',t))"""
    z=lua(role,'-',txt.encode()).decode().split()
    assert len(z)==3
    return tuple(z[:2]),float(z[2])
rounds=12;cpus=[2,3];seed=53521
os.sched_setaffinity(0,{2})
counts={}
for c in selected:
    _,t=run('off',c,5000)
    counts[c]=min(cases[c][3],max(100,round(5000*.021/max(t,1e-6))))
(out/'meta.json').write_text(json.dumps(dict(cpus=cpus,seed=seed,rounds=rounds,counts=counts,cases={k:cases[k] for k in selected},hashes={k:hashlib.sha256(Path(exe).read_bytes()).hexdigest() for k,exe in exes.items()}),indent=2))
expected={};timings={}
with open(out/'time.csv','w') as f:
    w=csv.writer(f);w.writerow('batch cpu round case role count warm checksum ns_per_iteration'.split())
    for b,cpu in enumerate(cpus):
        os.sched_setaffinity(0,{cpu});r=random.Random(seed+b)
        for j in range(rounds):
            for c in r.sample(selected,len(selected)):
                n=counts[c]
                for role in r.sample(list(exes),len(exes)):
                    val,t=run(role,c,n);assert t>0 and val==expected.setdefault(c,val)
                    timings[b,j,c,role]=t*1e9/n
                    w.writerow([b,cpu,j,c,role,n,*val,round(t*1e9/n,5)])
                f.flush()
        print('batch',b,'ok',flush=True)
with open(out/'summary.csv','w') as f:
    w=csv.writer(f);w.writerow('case batch C_ns main_ns off_ns on_ns on_off repeat_off on_main on_C'.split())
    for c in selected:
        for b in (0,1,'all'):
            grid=[(k,j) for k in range(2) if k==b or b=='all' for j in range(rounds)]
            med=lambda h:round(st.median(timings[k,j,c,h] for k,j in grid),3)
            ratio=lambda h,r:round(st.median(timings[k,j,c,h]/timings[k,j,c,r] for k,j in grid),5)
            w.writerow([c,b,*map(med,['C','main','off','on']),ratio('on','off'),ratio('repeat','off'),ratio('on','main'),ratio('on','C')])
