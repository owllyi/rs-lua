"""Compare C, prior Rust and next Rust for argument and result handling."""
import csv
import itertools
import os
import subprocess
import sys

mode, *paths = sys.argv[1:]
assert len(paths) == 3
count = int(os.getenv("LUA_CALL_COUNT", "200000"))
assert 0 < count <= 10000000
cases = {}
if mode == "args":
    for n in (0, 2, 16, 48):
        params = ",".join(f"p{i}" for i in range(n))
        params = params + "," if params else ""
        for supplied in sorted({min(1, n), n, n+2}):
            args = ",".join(str(i+1) for i in range(supplied))
            first = "p0" if n else "nil"
            last = f"p{n-1}" if n else "nil"
            cases[f"{n}-fixed-{supplied}-given"] = f"""
local function f({params}...) return {first},{last},... end
local sum=0
local t=os.clock()
for i=1,{count} do
  local x,y,z,w=f({args})
  sum=sum+(x or 0)+(y or 0)+(z or 0)+(w or 0)
end
"""
elif mode == "results":
    for actual, wanted in ((0, 1), (1, 1), (1, 12), (4, 2), (8, 8), (16, 16)):
        ret = ",".join(str(i+1) for i in range(actual))
        dest = ",".join(f"v{i}" for i in range(wanted))
        cases[f"{actual}-to-{wanted}"] = f"""
local function f(x) if x<0 then return end return {ret} end
local sum=0
local t=os.clock()
for i=1,{count} do
  local {dest}=f(i)
  sum=sum+(v0 or 0)+(v{wanted-1} or 0)
end
"""
else:
    raise SystemExit("expected args or results")
writer = csv.writer(sys.stdout, lineterminator="\n")
writer.writerow(["case", "round", "c", "before", "after", "sum"])
for label, source in cases.items():
    code = source + "print(os.clock()-t,sum)"
    for i, order in enumerate(list(itertools.permutations(range(3))) * 3):
        times = [None]*3
        sums = set()
        for j in order:
            elapsed, total = subprocess.check_output(
                [paths[j], "-E", "-e", code], text=True, timeout=30).split()
            times[j] = float(elapsed)
            sums.add(total)
        assert len(sums) == 1
        if i >= 6:
            writer.writerow([label, i-5, *times, sums.pop()])
    sys.stdout.flush()
