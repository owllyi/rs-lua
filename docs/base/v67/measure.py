"""Callgrind exclusive costs. Pass C, V6, late protection, direct array, inline, fused."""
import csv,re,subprocess,sys,tempfile
from pathlib import Path
hosts=dict(zip("C V6 late array inline fused".split(),sys.argv[1:],strict=True))
probe=Path(__file__).resolve().parent.parent/"v66/probe.lua"
w=csv.writer(sys.stdout,lineterminator="\n")
w.writerow("host mode offset n total execute pset slot array_write generic".split())
results={}
with tempfile.TemporaryDirectory() as tmp:
    profile=Path(tmp)/"trace"
    for h,b in hosts.items():
        for mode in ("arith","store"):
            for k in (1,-5):
                for n in (5000,25000):
                    output=subprocess.check_output(["valgrind","-q","--tool=callgrind",
                        "--callgrind-out-file="+str(profile),b,"-E",probe,mode,str(k),str(n)],text=True)
                    result=output.split()[0]
                    if results.setdefault((mode,n),result)!=result: raise ValueError(output)
                    data=subprocess.check_output(["callgrind_annotate","--threshold=100","--auto=no",profile],text=True)
                    costs=[0]*6
                    for line in data.splitlines():
                        m=re.match(r"^\s*([0-9,]+)\s+\(.*?\)\s+(.*)",line)
                        if not m: continue
                        for j,key in enumerate(("PROGRAM TOTALS","luaV_execute","luaH_pset","write_slot","write_array","generic_set")):
                            if key in m[2]: costs[j]+=int(m[1].replace(",",""))
                    if not costs[0] or not costs[1]: raise ValueError((h,costs))
                    w.writerow([h,mode,k,n,*costs])
                    sys.stdout.flush()
