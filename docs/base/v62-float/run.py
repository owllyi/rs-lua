"""Pin, randomize and verify results for all builds. Pass reference, then six hosts."""
import csv,sys,os,subprocess,random
from pathlib import Path
names="lua base lazy outline pair forced scalar".split()
hosts=dict(zip(names,sys.argv[1:],strict=True))
root=Path(__file__).parent
cases={"p01":["tests/runtime_matrix.lua","p01"],"p06":["tests/runtime_matrix.lua","p06"],
       "xor":[root.parent/"v62-full-layout/control.lua"],"float":[root.parent/"v62-loop/float.lua"]}
for test in (root/"check.lua","tests/dispatch_edges.lua","tests/while_dispatch.lua",root.parent/"v62-loop/slots.lua"):
    expected=subprocess.check_output([hosts["lua"],"-E",test],timeout=20)
    for h in hosts.values():
        if subprocess.check_output([h,"-E",test],timeout=20)!=expected:
            raise ValueError((h,test))
w=csv.writer(sys.stdout,lineterminator="\n")
w.writerow("cpu round case host result ms".split())
results={}
for cpu in (2,3):
    rng=random.Random(7200+cpu)
    os.sched_setaffinity(0,{cpu})
    for n in range(10):
        for case in rng.sample(list(cases),len(cases)):
            for name in rng.sample(names,len(names)):
                result,sec=subprocess.check_output([hosts[name],"-E",*cases[case]],text=True,timeout=15).split()
                if results.setdefault(case,result)!=result or float(sec)<=0: raise ValueError(name)
                w.writerow([cpu,n,case,name,result,float(sec)*1000])
        sys.stdout.flush()
