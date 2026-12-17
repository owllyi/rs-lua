"""Diagnostic only. Use the extracted json.lua fixture with C and Rust CLI paths."""
import csv
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from fixture import fixed_decode
from runner import restrict, setup

paths = [Path(p).resolve(strict=True) for p in sys.argv[1:]]
os.sched_setaffinity(0, {min(os.sched_getaffinity(0))})
writer = csv.writer(sys.stdout, lineterminator="\n")
writer.writerow(["pair","c","rs","c_cached","rs_cached"])
source = next(Path("json.lua").glob("*/json.lua")).read_text()
cached = "local _sub,_byte=string.sub,string.byte\n" + source.replace(
    "str:sub(", "_sub(str,").replace("str:byte(", "_byte(str,")
with tempfile.TemporaryDirectory(dir=".") as tmp:
    root = Path(tmp).resolve()
    (root / "fixture").mkdir()
    for name, text in (("original",source),("cached",cached)):
        (root / "fixture" / (name+".lua")).write_text(text)
    for i in range(28):
        times = [None]*4
        for offset in range(4):
            j = (i+offset)%4
            module = "cached" if j >= 2 else "original"
            code = setup(str(root/"fixture"), module+".lua")+";"+fixed_decode()+"""
work()
collectgarbage()
local t=os.clock()
local total=0
for i=1,120 do total=total+work() end
assert(total==528*120)
print(os.clock()-t)
"""
            times[j] = float(subprocess.check_output(
                [paths[j%2], "-E", "-e", code], cwd=root, env={"LC_ALL":"C"},
                preexec_fn=restrict, timeout=10))
        if i>=4:
            writer.writerow([i-3,*times])
