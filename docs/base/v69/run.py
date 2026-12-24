"""Run with python3 run.py C PROBE from this directory."""
import os, csv, random, subprocess, sys, tempfile
from pathlib import Path
hosts=dict(C=sys.argv[1],guard=sys.argv[2],repeat=sys.argv[2],direct=sys.argv[2])
def env(h):
    return dict(os.environ,PROBE_DIRECT=str(int(h=="direct")))
ast = '''local function eval(x)
 if type(x)=="number" then return x end
 return eval(x[1])+eval(x[2])
end
local tree=seed
for i=1,9 do tree={tree,tree} end
return eval(tree)'''
depth = '''local function eval(x,d)
 if d==0 then return x end
 return eval(x[1],d-1)+eval(x[2],d-1)
end
local tree=seed
for i=1,9 do tree={tree,tree} end
return eval(tree,9)'''
cases = dict(ast=ast,depth=depth)
for name, fn in [('builtin','type'),('abs','math.abs'),('identity','function(x) return x end')]:
    expr = 'f(seed)'
    cases[name]=f'local f={fn} local y for i=1,1023 do y={expr} end assert(y) return seed*512'
def source(body,n):
    return f'''local function run(seed)
{body}
end
assert(run(7)==3584)
local t=os.clock()
local s=0
for j=1,{n} do s=s+run(j) end
assert(s==256*{n}*({n}+1))
print(os.clock()-t)'''
prefix = ''
cases={k:cases[k] for k in ("ast","builtin","abs","identity","depth")}
rng=random.Random(68)
with open(prefix+'time.csv','w') as out:
    w=csv.writer(out,lineterminator='\n')
    w.writerow(['round','case','host','ns_per_1023rd'])
    for r in range(20):
        for k in rng.sample(list(cases),len(cases)):
            for h in rng.sample(list(hosts),4):
                seconds=float(subprocess.check_output([hosts[h],'-E','-'],env=env(h),text=True,input=source(cases[k],900)))
                w.writerow([r,k,h,round(seconds*1e9/(900*1023),4)])
        out.flush()
with tempfile.TemporaryDirectory() as tmp,open(prefix+'ir.csv','w') as out:
    w=csv.writer(out,lineterminator='\n')
    w.writerow(['case','host','instructions_per_1023rd'])
    p=Path(tmp)/'cg'
    for k,body in cases.items():
        for h in ('C','guard','direct'):
            counts=[]
            for n in (2,10):
                subprocess.run(['valgrind','--tool=callgrind','-q','--callgrind-out-file='+str(p),hosts[h],'-E','-'],
                               env=env(h),input=source(body,n),text=True,stdout=subprocess.DEVNULL,check=True)
                counts.append(int(p.read_text().split('summary: ')[1].split()[0]))
            w.writerow([k,h,round((counts[1]-counts[0])/8184,2)])
            out.flush()
