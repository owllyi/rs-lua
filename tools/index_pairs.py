"""Compare official, baseline and candidate CLI builds on integer reads."""
import csv
import itertools
import os
import subprocess
import sys

os.sched_setaffinity(0, {min(os.sched_getaffinity(0))})
paths = sys.argv[1:]
assert len(paths) == 3
writer = csv.writer(sys.stdout, lineterminator="\n")
writer.writerow(["case", "round", "c", "before", "after", "sum"])
for name, key in (("fixed", "1"), ("local", "key"), ("changing", "i&3"),
                  ("hash", "negative"), ("field", "'x'"),
                  ("scatter", "((i * 37) & 1023) + 1"),
                  ("while", "i&3")):
    loop = ("local i=0 while i<3000000 do i=i+1" if name == "while"
            else "for i=1,3000000 do")
    init = "for i=1,1024 do a[i]=i*3 end" if name == "scatter" else ""
    code = f"""
local a={{[0]=1,2,3,4,x=8,[-1]=5}}
local key,negative,s=1,-1,0
{init}
local t=os.clock()
{loop} s=s+a[{key}] end
print(os.clock()-t,s)
"""
    for i, order in enumerate(list(itertools.permutations(range(3))) * 4):
        times = [None]*3
        sums = set()
        for j in order:
            seconds, total = subprocess.check_output(
                [paths[j], "-E", "-e", code], text=True, timeout=10).split()
            times[j] = float(seconds)
            sums.add(total)
        assert len(sums) == 1
        if i >= 6:
            writer.writerow([name, i - 5, *times, sums.pop()])
