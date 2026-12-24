import csv,random,sys,subprocess,statistics,tempfile,pathlib
hosts=dict(zip(('C','V6','typed','int'),sys.argv[1:],strict=True))
cases={}
for k in [0,1,-1]:
    cases[str(k)]=f'local t,k={{1,[0]=1,[-1]=1}},{k} for i=1,n do t[k]=i end return t[k]'
for shift in [0,1]:
    cases['hot'+str(shift)]=f'''local sum=0
for j=1,n do
 local t={{}}
 local seed=17+j%7
 for i=1,8192 do
  local k=(i*seed)%5+{shift}
  if i%11~=0 then t[k]=(t[k] or 0)+(i%103+1)*(i%7+1) end
 end
 for k,v in pairs(t) do sum=sum+v*(k-{shift}+1) end
end
return sum'''
cases['miss']='local t={} for i=1,n do t[-i]=i end return t[-n]+t[-1]'
def run(h,k,n,p=None):
    src=f'local function f(n) {cases[k]} end local t=os.clock() local x=f({n}) print(x,os.clock()-t)'
    cmd=[hosts[h],'-E','-']
    if p: cmd=['valgrind','-q','--tool=callgrind','--callgrind-out-file='+str(p)]+cmd
    x,t=subprocess.check_output(cmd,input=src,text=True).split()
    key=('hot' if k.startswith('hot') else k,n)
    assert checks.setdefault(key,x)==x
    if p: return int(p.read_text().split('summary: ')[1].split()[0])
    return float(t)*1e9/n
checks={}
rng=random.Random(623)
with open('samples.csv','w') as f,tempfile.TemporaryDirectory() as d:
    w=csv.writer(f,lineterminator='\n')
    w.writerow(['metric','case','host','round','value'])
    for r in range(15):
        for k in rng.sample(list(cases),len(cases)):
            for h in rng.sample(list(hosts),4):
                n=32 if k.startswith('hot') else 100000 if k=='miss' else 1000000
                w.writerow(['ns',k,h,r,run(h,k,n)])
        f.flush()
    p=pathlib.Path(d)/'cg'
    for k in cases:
        for h in hosts:
            a,b=(1,8) if k.startswith('hot') else (100,10100)
            w.writerow(['Ir',k,h,0,(run(h,k,b,p)-run(h,k,a,p))/(b-a)])
            f.flush()
