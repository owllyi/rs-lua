"""Measure marginal Ir in pinned exports. No timings from these processes."""
import sys,os,csv
from pathlib import Path
sys.path[:0]=['tools/v8/r0','benchmarks/lua-suite']
from inputs import workloads,run
from run import SOURCE
d,c=map(Path,sys.argv[1:3])
w=csv.writer(sys.stdout,lineterminator='\n')
w.writerow(['case','variant','Ir2','Ir4','delta'])
for h in sys.argv[3:]:
    for j in [2,4]:
        cases=workloads(SOURCE,j)
        if j==2:counts={}
        for k in cases:
            ref=run(cases,c,k)[0]
            path=d/'r2.cg'
            val,err=run(cases,d/h,k,os.environ['VG'],'--tool=callgrind','--callgrind-out-file='+str(path))
            assert val==ref,(k,h)
            n=int(path.read_text().split('totals:')[-1])
            if j==2:counts[k]=n
            else:w.writerow([k,h,counts[k],n,n-counts[k]])
            sys.stdout.flush()
