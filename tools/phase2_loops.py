"""Interleave fresh processes. CPU time covers only the Lua loop, in seconds."""
from statistics import median
import subprocess
import sys

CASES = (
    ("integer", "local x=0 for i=1,20000000 do x=x+i end", 200000010000000),
    ("call", "local function f(i)return i end local x=0 for i=1,500000 do x=x+f(i) end", 125000250000),
    ("addi", "local function f(i)return i+1 end local x=0 for i=1,500000 do x=x+f(i) end", 125000750000),
    ("constant", "local function f()return 42 end local x=0 for i=1,500000 do x=x+f() end", 21000000),
    ("binary", "local function f(i,j)return i+j end local x=0 for i=1,500000 do x=x+f(i,1) end", 125000750000),
    ("closure", "local j=1 local function f(i)return i+j end local x=0 for i=1,500000 do x=x+f(i) end", 125000750000),
    ("float", "local x=0.0 for i=1.0,20000000.0 do x=x+i end", 200000010000000),
)

if len(sys.argv) != 4:
    raise SystemExit("usage: phase2_loops.py OFFICIAL BEFORE AFTER")
for name, loop, expected in CASES:
    samples = [[], [], []]
    for i in range(17):
        for k in range(3):
            j = (i + k) % 3
            script = "local t=os.clock() " + loop + " print(os.clock()-t,x)"
            seconds, value = subprocess.check_output(
                [sys.argv[j + 1], "-E", "-e", script], timeout=20).split()
            if float(value) != expected:
                raise RuntimeError((name, j, value))
            samples[j].append(float(seconds))
    c, before, after = map(median, samples)
    print(name, c, before, after, "after/C", round(after/c, 3),
          "after/before", round(after/before, 3), flush=True)
