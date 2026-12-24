"""Read-only Callgrind differential against a pinned copy of the portable suite."""
import csv,subprocess,sys,tempfile
from pathlib import Path
suite=Path(sys.argv[1])/"cases.lua"
source=suite.read_text()
assert 'for i=1,8192 do v=v*0.97' in source
hosts=dict(zip(("C","V6","inline","full"),sys.argv[2:],strict=True))
w=csv.writer(sys.stdout,lineterminator="\n")
w.writerow("host reps result Ir Dr Dw Bc Bi".split())
results={}
with tempfile.TemporaryDirectory() as tmp:
    file=Path(tmp)/"profile"
    for h,exe in hosts.items():
        for reps in (2,14):
            out=subprocess.run(["valgrind","-q","--tool=callgrind","--branch-sim=yes",
                "--cache-sim=yes","--callgrind-out-file="+str(file),exe,"-E","-"],
                input=f"local case,reps='motion',{reps}\n"+source,
                check=True,capture_output=True,text=True,timeout=60)
            warm,result,sec=out.stdout.split()
            if results.setdefault(reps,(warm,result))!=(warm,result):
                raise ValueError(h)
            lines=file.read_text().splitlines()
            def get(key):
                return next(l.split()[1:] for l in lines if l.startswith(key+":"))
            counters=dict(zip(get("events"),map(int,get("summary"))))
            w.writerow([h,reps,result,*[counters[k] for k in ("Ir","Dr","Dw","Bc","Bi")]])
