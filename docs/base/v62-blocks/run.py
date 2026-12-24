import csv, random, os, sys, subprocess
from pathlib import Path

hosts=sorted(Path(sys.argv[1]).glob("b[01][01][01][01]"))
assert len(hosts)==16
w=csv.writer(sys.stdout,lineterminator="\n")
w.writerow(["cpu","round","case","XYZT" if "sub" in sys.argv[2:] else "DFAG","ms"])
for cpu in (2,3):
    os.sched_setaffinity(0,{cpu})
    rng=random.Random(6408+cpu)
    for i in range(12):
        for case in rng.sample([0,1],2):
            for host in rng.sample(hosts,len(hosts)):
                value=float(subprocess.check_output([host,str(case)],timeout=5))
                assert value>0
                w.writerow([cpu,i,("sum","array")[case],host.name[1:],value])
        sys.stdout.flush()
