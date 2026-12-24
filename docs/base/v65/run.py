"""Run from repo root with approved third-party fixtures and seven binaries."""
import csv,os,random,subprocess,sys
from pathlib import Path
sys.path.insert(0,"tools")
from v5_matrix import run,pipelines,WORKLOADS
root=Path(__file__).resolve().parent
hosts=dict(zip("C main V6 direct call capture plus".split(),map(Path,sys.argv[2:]),strict=True))
scripts=pipelines(Path(sys.argv[1]))
cases=list(WORKLOADS)+["orders","callback"]
for test in (root/"check.lua",Path("tests/dispatch_edges.lua"),Path("tests/while_dispatch.lua")):
    out=subprocess.check_output([hosts["C"],"-E",test],timeout=15)
    for name,h in hosts.items():
        assert subprocess.check_output([h,"-E",test],timeout=15)==out,(name,test)
w=csv.writer(sys.stdout,lineterminator="\n")
w.writerow("cpu round case host result ms".split())
expected={}
for cpu in (2,3):
    os.sched_setaffinity(0,{cpu})
    rng=random.Random(6500+cpu)
    for n in range(10):
        for case in rng.sample(cases,len(cases)):
            for name in rng.sample(list(hosts),len(hosts)):
                h=hosts[name]
                if case in ("orders","callback"):
                    result,secs=subprocess.check_output([h,"-E",root/"orders.lua",case],text=True,timeout=15).split()
                    ms=float(secs)*1000
                else:
                    result,ms,_=run(h,case,scripts,None)
                assert ms>0 and expected.setdefault(case,result)==result,(case,name)
                w.writerow([cpu,n,case,name,result,ms])
        sys.stdout.flush()
