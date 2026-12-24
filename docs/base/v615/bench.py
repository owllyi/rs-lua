"""Arguments: official luac, official lua, layout directory, screen or confirm."""
import csv,random,subprocess,sys
from pathlib import Path
luac,c,root,mode=sys.argv[1:]
assert mode in ('screen','confirm','phase')
long=mode!='screen'
root=Path(root)
if mode=='phase':
    targets=['common-0']+[f'{h}-{n+i}' for h,n in [('common',784),('combined',16)] for i in (0,16,32,48)]
elif long:
    targets=['common-0','common-720','common-4048','common-4816',
             'combined-0','combined-3280','combined-4048']
else:
    targets=sorted(x['name'] for x in csv.DictReader(open('verify.csv')))
hosts={k:root/k for k in targets}
hosts.update(C=c,repeat=root/'common-0')
init='local m={} for i=1,16 do m[i]={} for j=1,16 do m[i][j]=(i*j+17)%17 end end '
cases={'add4':'for i=1,N do s=s+i s=s+i s=s+i s=s+i end',
       'matrix':'for rep=1,N do for i=1,16 do for j=1,16 do local v=0 for k=1,16 do v=v+m[i][k]*m[k][j] end s=s+v*(i+j) end end end'}
def program(k):
    n=(4000000 if k=='add4' else 640) if long else (600000 if k=='add4' else 96)
    code=(init if k=='matrix' else '')+'local s,t=0,{1,e=2} local start=os.clock() '+cases[k].replace('N',str(n))+' print(os.clock()-start,s)'
    return subprocess.check_output([luac,'-o','-','-'],input=code.encode())
programs={k:program(k) for k in cases}
checks={}
rng=random.Random(617 if mode=='phase' else 615+long)
with open(mode+'.csv','w') as f:
    w=csv.writer(f,lineterminator='\n')
    w.writerow(['cpu','round','case','host','seconds','checksum'])
    for cpu in (2,3):
        for i in range(12 if long else 5):
            for k in rng.sample(list(cases),2):
                for h in rng.sample(list(hosts),len(hosts)):
                    sec,s=subprocess.check_output(['taskset','-c',str(cpu),hosts[h],'-E','-'],input=programs[k]).decode().split()
                    assert checks.setdefault(k,s)==s and float(sec)>0
                    w.writerow([cpu,i,k,h,sec,s])
            f.flush()
