"""Second independent pass. Preserve the original screen."""
import sys,os,csv,random
from pathlib import Path
sys.path.insert(0,'benchmarks/lua-suite')
from run import invoke
d=Path(sys.argv[1])
hosts={'C':Path(sys.argv[2]),'V6':d/'base','V6r':d/'base','A':d/'A','B':d/'B','AB':d/'AB'}
cases=sys.argv[3:]
w=csv.writer(sys.stdout,lineterminator='\n')
w.writerow('batch round case host reps checksum ms'.split())
counts={}
seen={}
for b,cpu in enumerate([2,3]):
    os.sched_setaffinity(0,{cpu})
    rng=random.Random(5017+b)
    for i in range(20):
        for k in rng.sample(cases,len(cases)):
            if k not in counts:
                _,ms,err=invoke(hosts['C'],k,8)
                assert not err and ms>0
                counts[k]=max(1,round(480/ms))
            for h in rng.sample(list(hosts),len(hosts)):
                val,ms,err=invoke(hosts[h],k,counts[k])
                assert not err and ms>0 and seen.setdefault(k,val)==val
                w.writerow([b,i,k,h,counts[k],val[1],ms])
            sys.stdout.flush()
