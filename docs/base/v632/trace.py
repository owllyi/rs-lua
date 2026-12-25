"""Linux x86-64, Callgrind and GNU objdump. Arguments: luac C V6."""
from collections import Counter
from pathlib import Path
import csv,re,subprocess,sys,tempfile
luac,*bins=sys.argv[1:]
from cg import sample
ops={'FORLOOP':'','MOVE':'p=i','MULK':'local v=i*17','ADD':'s=s+c',
     'full':'local v=i*17 p=i q=v x=c y=d s=s+x+y'}
with tempfile.TemporaryDirectory() as tmp,open('counts.csv','w') as out:
    w=csv.writer(out,lineterminator='\n')
    w.writerow(['host','op','total','rsp','jump','other_mem','rest','process_delta'])
    for host,exe in zip(['C','V6'],bins,strict=True):
        asm={}
        for l in subprocess.check_output(['objdump','-d','--no-show-raw-insn',exe],text=True).splitlines():
            m=re.match(r'\s*([a-f0-9]+):\s+(.+)',l)
            if m: asm[int(m[1],16)]=m[2]
        paths={}
        for op,body in ops.items():
            samples=[]
            for n in (100,10100):
                code=f"""
local r,u={{a=0,b=0}},{{c=3,d=7}}
local c,d,p,q,x,y,s=3,7,0,0,0,0,0
local t=os.clock()
for i=1,{n} do
 {body}
end
local dt=os.clock()-t
print(s+p+q+r.a+r.b,dt)
"""
                bc=subprocess.check_output([luac,'-s','-o','-','-'],input=code.encode())
                a,t,r=sample(exe,bc,Path(tmp)/'out')
                assert int(r.split()[0])==dict(FORLOOP=0,MOVE=n,MULK=0,ADD=3*n,full=28*n)[op]
                samples.append((a,t))
            (a,s),(b,t)=samples
            path=Counter({addr:round(k/10000) for (fn,addr),k in (b-a).items() if k>5000 and fn=='luaV_execute'})
            assert abs(sum(path.values())-(t-s)/10000)<1
            if op not in ('FORLOOP','full'):
                path.subtract(paths['FORLOOP'])
                assert min(path.values())>=0
            paths[op]=+path
            cats=Counter()
            with open(Path('.')/f'v632-{host}-{op}.txt','w') as detail:
                for addr,k in sorted((+path).items()):
                    x=asm[addr]
                    cat=1 if x.startswith('j') else 3 if x.startswith('lea') else 0 if '%rsp)' in x else 2 if '(' in x else 3
                    cats[cat]+=k
                    print(k,hex(addr),x.split(" <")[0],file=detail)
            w.writerow([host,op,sum(path.values()),*[cats[j] for j in range(4)],(t-s)/10000])
            out.flush()
        assert paths['full']==paths['FORLOOP']+paths['MULK']+sum([paths['MOVE']]*4+[paths['ADD']]*2,Counter())
