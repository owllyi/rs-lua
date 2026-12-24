"""python3 run.py C ITER cases.lua (V6.9 iterator probe, direct mode)."""
import csv,itertools,os,random,subprocess,sys,tempfile
from pathlib import Path
c,probe,suite=sys.argv[1:]
raw=Path(suite).read_text().split('function cases.spatial')[0]
cases={}
for loop,field,call in itertools.product('NI','AK','BM'):
    s=raw
    if loop=='N':
        s=s.replace('for i,u in ipairs(units) do','for i=1,128 do local u=units[i]')
    if field=='A':
        for i,k in enumerate(('hp','armor','energy'),1):
            s=s.replace('.'+k,f'[{i}]').replace(k+'=','')
    if call=='B':
        s=s.replace('t.hp=math.max(0,t.hp-20+t.armor)','local v=t.hp-20+t.armor if v<0 then v=0 end t.hp=v').replace('t[1]=math.max(0,t[1]-20+t[2])','local v=t[1]-20+t[2] if v<0 then v=0 end t[1]=v')
    cases[loop+field+call]=s
for name,body in dict(localval='x=x+3 if x>=20 then x=x-20 end score=score+x',
                      array='u[1]=u[1]+3 if u[1]>=20 then u[1]=u[1]-20 end score=score+u[1]',
                      field='u.e=u.e+3 if u.e>=20 then u.e=u.e-20 end score=score+u.e').items():
    cases[name]='local cases={} function cases.combat(seed) local score,x,u=0,seed,{seed,e=seed} for i=1,4096 do '+body+' end return score end'
def run(k,h,n,path=None):
    code=cases[k]+f'\nlocal sum=0 local t=os.clock() for i=1,{n} do sum=sum+cases.combat(17+i%7) end print(sum,os.clock()-t)'
    cmd=[c if h=='C' else probe,'-E','-']
    if path:
        cmd=['valgrind','-q','--tool=callgrind','--callgrind-out-file='+str(path)]+cmd
    a,b=subprocess.check_output(cmd,input=code,text=True,env=dict(os.environ,PROBE_DIRECT='1')).split()
    ref='IKM' if len(k)==3 else 'localval'
    assert results.setdefault((ref,n),a)==a,(k,h,n,a)
    return float(b)
results={}
rng=random.Random(610)
with open('times.csv','w') as f:
    w=csv.writer(f,lineterminator='\n')
    w.writerow(['round','case','host','us'])
    for i in range(16):
        for k in rng.sample(list(cases),len(cases)):
            for h in rng.sample(['C','direct'],2):
                n=56 if len(k)==3 else 180
                w.writerow([i,k,h,round(run(k,h,n)*1e6/n,4)])
        f.flush()
with tempfile.TemporaryDirectory() as tmp,open('instructions.csv','w') as f:
    w=csv.writer(f,lineterminator='\n')
    w.writerow(['case','host','instructions'])
    p=Path(tmp)/'out'
    for k in cases:
        for h in ('C','direct'):
            a=[]
            for n in (1,8):
                run(k,h,n,p)
                a.append(int(p.read_text().split('summary: ')[1].split()[0]))
            w.writerow([k,h,round((a[1]-a[0])/7)])
            f.flush()
