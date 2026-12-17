"""Paired Lua frame cleanup benchmark. Arguments are C, old Rust, new Rust."""
import csv
import itertools
import subprocess
import sys

paths = sys.argv[1:4]
count = int(sys.argv[4]) if len(sys.argv) == 5 else 300000
assert 0 < count <= 10000000
expected = count * (count + 3) // 2
assert len(paths) == 3
writer = csv.writer(sys.stdout, lineterminator="\n")
writer.writerow(["case", "round", "c", "before", "after", "sum"])
for n in (0, 8, 32, 96):
    # An untaken branch reserves temporaries in the prototype but does not
    # initialize them explicitly during the timed loop.
    locals_ = ",".join(f"v{i}" for i in range(n))
    branch = f"if x<0 then local {locals_} return v0 end" if n else (
        "if x<0 then return nil end")
    source = f"""
local function f(x)
  {branch}
  return x+1
end
assert(f(-1)==nil)
local sum=0
local t=os.clock()
for i=1,{count} do sum=sum+f(i) end
assert(sum=={expected})
print(os.clock()-t,sum)
"""
    for i, order in enumerate(list(itertools.permutations(range(3))) * 3):
        times = [None] * 3
        for j in order:
            elapsed, total = subprocess.check_output(
                [paths[j], "-E", "-e", source], text=True, timeout=20).split()
            assert int(total) == expected
            times[j] = float(elapsed)
        if i >= 6:
            writer.writerow([f"locals-{n}", i - 5, *times, total])
    sys.stdout.flush()
