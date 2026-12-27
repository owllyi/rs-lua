"""Differential work counts and in-script CPU timing, ordinary Lua sources."""
import csv,os,random,subprocess,sys,tempfile
from pathlib import Path

cases={
    "loop": ("", "",0),
    "zero": ("", "f()",0),
    "id": ("return x", "v=f(v)",0),
    "add": ("return x+1","v=f(v)",1),
    "inline": ("","v=v+1",1),
    "missing": ("return x", "v=f(v)",0),
    "two": ("return x,x", "v=f(v)",0),
    "self": ("if d==0 then return x end local t=f(x,d-1) return t", "v=f(v,7)",0),
}
def source(key,n):
    body,op,inc=cases[key]
    params='x,d' if key=='self' else 'x'
    if key=='missing':
        params,body='x,a,b,c','return x'
    return f'''local function f({params}) {body} end
local v=1
local t=os.clock()
for j=1,{n} do
{(op+chr(10))*8}
end
local elapsed=os.clock()-t
assert(v=={1+8*n*inc})
print(v,elapsed)
'''
metric=sys.argv[1]
hosts=dict(v.split('=',1) for v in sys.argv[2:])
rng=random.Random(910)
writer=csv.writer(sys.stdout)
writer.writerow(['host','case','round',metric])
with tempfile.TemporaryDirectory() as tmp:
    script=Path(tmp)/'call.lua'
    out=Path(tmp)/'cg'
    for rep in range(1 if metric=='ir' else 10):
        os.sched_setaffinity(0,{1+rep%2})
        for case in rng.sample(list(cases),len(cases)):
            factor=8 if case=='self' else 1
            for name in rng.sample(list(hosts),len(hosts)):
                values=[]
                for n in ([256//factor,2304//factor] if metric=='ir' else [180000//factor]):
                    script.write_text(source(case,n))
                    prefix=['valgrind','-q','--tool=cachegrind','--cachegrind-out-file='+str(out)] if metric=='ir' else []
                    res=subprocess.check_output([*prefix,hosts[name],str(script)],text=True,timeout=60)
                    if metric=='ir':
                        values.append(int(out.read_text().split('summary:')[-1]))
                    else:
                        values.append(float(res.split()[1])*1e9/(8*n*factor))
                writer.writerow([name,case,rep,(values[1]-values[0])/16384 if metric=='ir' else values[0]])
                sys.stdout.flush()
