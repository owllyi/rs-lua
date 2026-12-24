import csv,pathlib,random,subprocess,sys,tempfile,statistics
hosts=dict(zip(['C','V6','one','boundary','both'],sys.argv[1:],strict=True))
def run(h,k,n,p=None):
    size=0 if k=='grow' else 65536
    init='for i=1,n do t[-i]=1 end' if k in ('restore','hit') else ''
    if k=='restore': init+=' for i=1,n do t[-i]=nil end'
    code=f"""local n={n}
local t=table.create(0,{size})
{init}
local start=os.clock()
for i=1,n do t[-i]=i end
local dt=os.clock()-start
for i=1,n do assert(t[-i]==i) end
print(dt)"""
    if p: code=code.replace('for i=1,n do assert(t[-i]==i) end','assert(t[-n]==n)')
    cmd=[hosts[h],'-E','-']
    if p: cmd=['valgrind','-q','--tool=callgrind','--callgrind-out-file='+str(p)]+cmd
    t=float(subprocess.check_output(cmd,input=code,text=True))
    if p: return int(p.read_text().split('summary: ')[1].split()[0])
    return t*1e9/n
rng=random.Random(624)
cases=['insert','grow','restore','hit']
with open('time.csv','w') as f:
    w=csv.writer(f,lineterminator='\n')
    w.writerow(['round','case','host','ns'])
    for r in range(21):
        for k in rng.sample(cases,4):
            for h in rng.sample(list(hosts),5):
                w.writerow([r,k,h,run(h,k,60000)])
with tempfile.TemporaryDirectory() as d:
    p=pathlib.Path(d)/'cg'
    for k in cases[:2]:
        for h in hosts:
            a,b=[run(h,k,n,p) for n in (100,5100)]
            print(k,h,a,b,(b-a)/5000)
