"""python3 suite.py C ITER cases.lua"""
import csv,os,random,subprocess,sys
from pathlib import Path
c,probe,suite=sys.argv[1:]
rng=random.Random(690)
src=Path(suite).read_text()
def run(k,h,n):
    code=f"local case,reps='{k}',{n}\n"+src
    out=subprocess.check_output([c if h=='C' else probe,'-E','-'],text=True,
        input=code,env=dict(os.environ,PROBE_DIRECT=str(int(h=='direct'))))
    a,b,t=out.split()
    return (a,b),float(t)
cases=['combat','spatial','events','path','pool','behavior']
n={k:max(5,round(0.014*10/max(run(k,'guard',10)[1],0.0001))) for k in cases}
refs={k:run(k,'C',n[k])[0] for k in cases}
with open('suite.csv','w') as f:
    w=csv.writer(f,lineterminator='\n')
    w.writerow(['round','case','host','seconds','reps','checksum'])
    for i in range(32):
        for k in rng.sample(cases,len(cases)):
            for h in rng.sample(['C','guard','repeat','direct'],4):
                check,t=run(k,h,n[k])
                assert check==refs[k] and t>0
                w.writerow([i,k,h,t,n[k],check[1]])
        f.flush()
