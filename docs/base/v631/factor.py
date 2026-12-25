import csv, random, os, subprocess, sys, hashlib, json
from pathlib import Path
luac,*args=sys.argv[1:]
hosts=dict(zip(['C','V6','typed','reuse'],args,strict=True))
for name,path in hosts.items():
    v=620 if name=='typed' else 628
    assert hashlib.sha256(Path(path).read_bytes()).hexdigest()==json.load(open(f'../v{v}/full/meta.json'))['hosts'][name]
hosts['repeat']=hosts['V6']
def compile_case(k,n):
    put='r.a=i r.b=v' if k[0]=='1' else 'p=i q=v'
    get='x=u.c y=u.d' if k[1]=='1' else 'x=c y=d'
    code=f"""
local r,u={{a=0,b=0}},{{c=3,d=7}}
local c,d,p,q,x,y,s=3,7,0,0,0,0,0
local t=os.clock()
for i=1,{n} do
 local v=i*17
 {put}
 {get}
 s=s+x+y
end
local dt=os.clock()-t
print(s+p+q+r.a+r.b,dt)
"""
    return subprocess.check_output([luac,'-s','-o','-','-'],input=code.encode())
cases=['00','01','10','11']
if __name__=="__main__":
    rng=random.Random(631)
    bc={k:compile_case(k,600000) for k in cases}
    if os.getenv('IR'):
        import tempfile,re
        with tempfile.TemporaryDirectory() as t:
            for k in cases:
                for h in list(hosts)[:4]:
                    a=[]
                    for n in (100,10100):
                        out=Path(t)/'cg'
                        subprocess.check_output(['valgrind','-q','--tool=callgrind','--callgrind-out-file='+str(out),hosts[h],'-E','-'],input=compile_case(k,n))
                        a.append(int(re.search(r'^summary: (\d+)',out.read_text(),re.M)[1]))
                    print(k,h,*a,(a[1]-a[0])/10000,flush=True)
        sys.exit()
    with open('times.csv','w') as f:
        w=csv.writer(f,lineterminator='\n')
        w.writerow(['cpu','round','case','host','seconds'])
        for r in range(12):
            for cpu in (2,3):
                os.sched_setaffinity(0,{cpu})
                for k in rng.sample(cases,4):
                    for h in rng.sample(list(hosts),5):
                        result,t=subprocess.check_output([hosts[h],'-E','-'],input=bc[k]).decode().split()
                        assert int(result)==16800000 and float(t)>0
                        w.writerow([cpu,r,k,h,t])
                f.flush()
