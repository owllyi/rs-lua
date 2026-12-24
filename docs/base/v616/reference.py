"""Independent confirmation of C layout sensitivity for V6.15 workloads."""
import csv,random,subprocess,sys,statistics as st
from pathlib import Path
root=Path(sys.argv[2])
cases={'add4':'for i=1,4000000 do s=s+i s=s+i s=s+i s=s+i end',
       'matrix':'for rep=1,640 do for i=1,16 do for j=1,16 do local v=0 for k=1,16 do v=v+m[i][k]*m[k][j] end s=s+v*(i+j) end end end'}
init='local m={} for i=1,16 do m[i]={} for j=1,16 do m[i][j]=(i*j+17)%17 end end '
def code(k):
    source=(init if k=='matrix' else '')+'local s,t=0,{1,e=2} local start=os.clock() '+cases[k]+' print(os.clock()-start,s)'
    return subprocess.check_output([sys.argv[1],'-o','-','-'],input=source.encode())
programs={k:code(k) for k in cases}
hosts={f'c{i}':root/f'ref-{32*i}' for i in range(4)}
hosts['repeat']=hosts['c0']
rng=random.Random(616)
checks={}
data={}
with open('reference.csv','w') as f:
    w=csv.writer(f,lineterminator='\n')
    w.writerow(['cpu','round','case','host','seconds','checksum'])
    for cpu in (2,3):
        for i in range(16):
            for k in rng.sample(list(cases),2):
                for h in rng.sample(list(hosts),len(hosts)):
                    sec,s=subprocess.check_output(['taskset','-c',str(cpu),hosts[h],'-E','-'],input=programs[k]).decode().split()
                    assert checks.setdefault(k,s)==s and float(sec)>0
                    data[cpu,i,k,h]=float(sec)
                    w.writerow([cpu,i,k,h,sec,s])
            f.flush()
for k in cases:
    for h in list(hosts)[1:]:
        x,y=[[data[cpu,i,k,h]/data[cpu,i,k,'c0'] for i in range(16)] for cpu in (2,3)]
        ci=sorted(st.median(rng.choices(x,k=16)+rng.choices(y,k=16)) for _ in range(4000))
        print(k,h,*[round(t,5) for t in [st.median(x+y),ci[100],ci[3899],st.median(x),st.median(y)]])
