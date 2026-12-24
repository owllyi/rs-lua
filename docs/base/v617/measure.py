import csv, random, subprocess, sys, tempfile, pathlib
width=int(sys.argv.pop()) if len(sys.argv)==4 else 1
hosts=dict(zip(('C','V6'),sys.argv[1:],strict=True))
cases=dict(empty='',call0='g()',call1='x=f(x)',call4='x=f(x,x,x,x)',ret2='x,y=h(x,y)',read='x=t.a',write='t.a=x',pair='t.a=t.a+1',add='x=x+1',array='x=t[1]',store='t[1]=x',nested='x=j(x)')
def run(k,b,n,cg=None):
    code=f"""
local function g() end
local function f(x) return x end
local function h(x,y) return x,y end
local function j(x) local a=f(x) return a end
local x,y,t=1,2,{{1,a=1}}
collectgarbage('stop')
local start=os.clock()
for i=1,{n} do {' '.join([cases[k]]*width)} end
local dt=os.clock()-start
assert(x+y+t.a+t[1]==5+{n*width if k in ('pair','add') else 0})
print(dt)
"""
    cmd=[hosts[b],'-E','-']
    if cg: cmd=['valgrind','--tool=callgrind','-q','--callgrind-out-file='+str(cg)]+cmd
    return float(subprocess.check_output(cmd,text=True,input=code))
with tempfile.TemporaryDirectory() as d,open('ir.csv','w') as out:
    p=pathlib.Path(d)/'out'
    w=csv.writer(out,lineterminator='\n')
    w.writerow(['case','host','ir100','ir1100','per_iter'])
    for k in cases:
        for b in hosts:
            a=[]
            for n in (100,1100):
                run(k,b,n,p)
                a.append(int(p.read_text().split('summary: ')[1].split()[0]))
            w.writerow([k,b,*a,(a[1]-a[0])/1000])
            out.flush()
rng=random.Random(617)
with open('time.csv','w') as out:
    w=csv.writer(out,lineterminator='\n')
    w.writerow(['round','case','host','ns'])
    for r in range(11):
        for k in rng.sample(list(cases),len(cases)):
            for b in rng.sample(list(hosts),2):
                w.writerow([r,k,b,run(k,b,2000000//width)*500*width])
