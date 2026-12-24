"""Run from docs/base/v629 with the C Lua path and layout directory."""
import csv, os, random, subprocess, sys
from pathlib import Path

suite = Path("../../../benchmarks/lua-suite/cases.lua").read_text()
hosts = {"C": sys.argv[1]}
matched = len(sys.argv) > 3
for name in ("V6", "reuse"):
    pads = (0, 16, 32, 48, 1424 if name == "V6" else 2672)
    if matched:
        pads = (1376, 1440, 1456, 1472) if name == "V6" else (0, 16, 32, 48)
    for pad in pads:
        key = f"{name}-{pad}"
        hosts[key] = str(Path(sys.argv[2]).resolve() / key)

rng = random.Random(629)
with open("matched.csv" if matched else "raw.csv", "w") as f:
    w = csv.writer(f, lineterminator="\n")
    w.writerow("case,cpu,round,host,total,setup,body,checksum".split(","))
    for case, marker, n in [("matrix", "  for i=1,16 do for j", 180),
                            ("scheduler", "  for i=1,64 do for _,job", 85)]:
        original = "local function base(seed)" + suite.split(
            f"function cases.{case}(seed)", 1)[1].split("\nend", 1)[0] + "\nend\n"
        split = original.replace("base(seed)", "part(seed)\n  local start=clock()").replace(
            marker, "  local mid=clock()\n" + marker).replace(
            "return s", "return s,mid-start,clock()-mid")
        code = f"local clock,n=os.clock,{n}\n" + original + split + """
for i=1,5 do assert(base(i)==part(i)) end
collectgarbage()
local x,y,a,b=0,0,0,0
local t=clock()
for i=1,n do x=x+base(i)*i end
local total=clock()-t
collectgarbage()
for i=1,n do
  local v,u,w=part(i)
  y=y+v*i a=a+u b=b+w
end
assert(x==y)
print(total,a,b,x)
"""
        ref = subprocess.check_output([hosts["C"], "-E", "-"], input=code, text=True).split()[-1]
        for r in range(10):
            for cpu in (2, 3):
                os.sched_setaffinity(0, {cpu})
                for h in rng.sample(list(hosts), len(hosts)):
                    row = subprocess.check_output([hosts[h], "-E", "-"], input=code, text=True).split()
                    assert row[-1] == ref and len(row) == 4
                    w.writerow([case, cpu, r, h, *row])
                f.flush()
