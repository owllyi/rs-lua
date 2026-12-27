"""Four-way dispatch diagnostics. Arguments: C, rust-lua, baseline, MS, layout directory."""
import csv
import os
from pathlib import Path
import random
import subprocess
import sys

hosts = dict(zip("CRAB", sys.argv[1:5]))
root = Path(sys.argv[5])
suite = Path("benchmarks/lua-suite/cases.lua").read_text()
pads = (0,16,32,48,64,80,96,112,928,1088)


def program(case, small=False):
    if case in ("matrix","closure","combat"):
        return f"local case,reps='{case}',{3 if small else 80}\n" + suite
    ops = ["x=y","a=true","b=false","c=7"]
    body = ops[:{"one":1,"two":2}.get(case,4)]
    body *= 128 // len(body)
    if case == "shuffle":
        random.Random(7131).shuffle(body)
    if case == "group":
        body.sort()
    n = 300 if small else 42000
    if case == "call":
        body = ["x=f(y)"] * 16
    return f"""local function f(v) return v end
local x,a,b,c,y=0,false,true,0,3
local t=os.clock()
for i=1,{n} do
{chr(10).join(body)}
end
local elapsed=os.clock()-t
print(x,c,string.format("%.6f",elapsed))
"""


cases = "matrix closure combat one two cycle group shuffle call".split()
if sys.argv[6] == "sim":
    for case in cases:
        for name,exe in hosts.items():
            out = root/"sim.cg"
            res = subprocess.run(["valgrind","--tool=cachegrind","--cache-sim=yes",
                "--branch-sim=yes","--cachegrind-out-file="+str(out),exe,"-E","-"],
                input=program(case,True),text=True,capture_output=True,check=True)
            print(case,name,out.read_text().split("summary:")[-1].strip(),flush=True)
    sys.exit()

rng = random.Random(928)
writer = csv.writer(sys.stdout)
writer.writerow(["cpu","case","round","host","ms"])
for cpu in (1,2):
    os.sched_setaffinity(0,{cpu})
    for case in cases:
        pool = dict(hosts)
        if case in ("matrix","closure","cycle","shuffle"):
            pool.update({h+str(p): root/h/f"vm{p}" for p in pads for h in "AB"})
        expected = None
        for repeat in range(6):
            order = list(pool)
            rng.shuffle(order)
            for name in order:
                result = subprocess.run([pool[name],"-E","-"],input=program(case),
                    capture_output=True,text=True,check=True,timeout=20)
                x,y,t = result.stdout.split()
                if expected is None:
                    expected = x,y
                assert (x,y)==expected, (case,name,x,y,expected)
                writer.writerow([cpu,case,repeat,name,1000*float(t)])
                sys.stdout.flush()
