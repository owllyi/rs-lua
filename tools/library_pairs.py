"""Pinned CPU, paired baseline/candidate runs with deterministic inputs."""
import csv
import os
import subprocess
import sys
from statistics import median

CASES = {
    "fixed": "local function f(a,b) return a+b,a-b end for i=1,n do local j,k=f(i,2) x=x+j-k end",
    "field": "local t={item=3} for i=1,n do x=x+t.item end",
    "method": "local s='abcdefgh' for i=1,n do local j=i%8+1 x=x+#s:sub(j,j) end",
    "slice": "local s='abcdefgh' local f=string.sub for i=1,n do local j=i%8+1 x=x+#f(s,j,j) end",
    "type": "local f=type for i=1,n do if f(i)=='number' then x=x+1 end end",
    "extract": "local function f(v,p,w) return (v>>p) & ((1<<w)-1) end for i=1,n do x=x+f(i,3,6) end",
    "inline_extract": "for i=1,n do x=x+((i>>3) & ((1<<6)-1)) end",
    "bit_mix": "local function f(v,k) return ((v~k) | 128) & 255 end for i=1,n do x=x+f(i,17) end",
    "bytes": "local s=('abcdef'):rep(50) for i=1,n do local a,b,c,d=s:byte(1,4) x=x+a+b+c+d end",
    "append": "local t=table.create(n,0) for i=1,n do t[i]=i end x=#t+t[n]",
    "replace": "local t=table.create(1024,0) for i=1,n do local k=i%1024+1 t[k]=i end x=#t+t[1]",
    "clear": "local t=table.create(n,0) for i=1,n do t[i]=i end for i=n,1,-1 do t[i]=nil end x=#t",
    "field": "local t={x=1} for i=1,n do t.x=t.x+i end x=t.x",
    "invoke": "local function f(a,b) return a+b,a-b end for i=1,n do local a,b=f(i,1) x=x+a-b end",
    "random": "local f=math.random for i=1,n do x=x+f(100) end",
    "extrema": "local f=math.max for i=1,n do x=x+f(i,100) end",
    "offset": "local f=utf8.offset for i=1,n do local a,b=f('ab中',3) x=x+a+b end",
    "backward": "local f=utf8.offset local s=('a中Ω😀'):rep(32) for i=1,50000 do local a,b=f(s,-120) x=x+a+b end",
    "length": "local f=utf8.len for i=1,n do x=x+f('ab中') end",
    "assert": "local f=assert for i=1,n do f(i>0) x=x+1 end",
    "closure": "local j=1 local function f(i)return i+j end for i=1,n do x=x+f(i) end",
    "integer": "for i=1,10000000 do x=x+i end",
}

if len(sys.argv) != 4:
    raise SystemExit("library_pairs.py C BEFORE AFTER")
os.sched_setaffinity(0, {1})
writer = csv.writer(sys.stdout, lineterminator="\n")
writer.writerow(["case","round","c","before","after","checksum"])
for name, loop in CASES.items():
    source = ("math.randomseed(17,33) local n,x=300000,0 local started=os.clock() "
              + loop + " print(os.clock()-started,x)")
    rows = []
    for i in range(16):
        times = [0.0]*3
        checks = set()
        for j in [(i+k)%3 for k in range(3)]:
            sec, val = subprocess.check_output([sys.argv[j+1], "-E", "-e", source],
                                                timeout=15).split()
            times[j] = float(sec)
            checks.add(int(val))
        if len(checks) != 1:
            raise RuntimeError((name,checks))
        if i:
            writer.writerow([name,i,*times,checks.pop()])
            rows.append(times)
    print(name, "new/old", round(median(c/b for a,b,c in rows),3),
          "new/C", round(median(c/a for a,b,c in rows),3), file=sys.stderr, flush=True)
