"""Randomized balanced timing of a set of executable variants."""
import sys,os,random,csv,subprocess
from pathlib import Path
out=csv.writer(sys.stdout)
out.writerow(['cpu','case','rep','host','ms'])
suite=Path('benchmarks/lua-suite/cases.lua').read_text()
rng=random.Random(int(sys.argv[1]))
for cpu in (1,2):
    os.sched_setaffinity(0,{cpu})
    for case in sys.argv[3].split(','):
        ref=None
        for j in range(int(sys.argv[2])):
            if not j%2:
                order=sys.argv[4:]
                rng.shuffle(order)
            for h in order[::1 if not j%2 else -1]:
                src=f"local case,reps='{case}',155\n"+suite
                x,y,t=subprocess.check_output([h,'-E','-'],input=src,text=True,timeout=20).split()
                if ref is None:
                    ref=x,y
                assert ref==(x,y)
                out.writerow([cpu,case,j,Path(h).name,1000*float(t)])
                sys.stdout.flush()
