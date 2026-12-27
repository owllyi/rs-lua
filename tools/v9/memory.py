"""Use the normal measurement's exact work counts. Linux only."""
import csv
import os
from pathlib import Path
import subprocess
import sys

exe, timing = sys.argv[1:]
source = (Path(__file__).resolve().parents[2] / 'benchmarks/lua-suite/cases.lua').read_text()
source += '''
local heap=collectgarbage("count")
collectgarbage("collect")
local live=collectgarbage("count")
local f=assert(io.open("/proc/self/status"))
local s=f:read("a")
f:close()
print(heap,live,s:match("VmHWM:%s*(%d+)"))
'''
seen = set()
print('case,mode,heap_kib,retained_kib,hwm_kib')
with open(timing) as records:
    for row in csv.DictReader(records):
        name = row['case']
        if name in seen:
            continue
        if not name.isalpha():
            raise ValueError(name)
        seen.add(name)
        script = f"local case,reps='{name}',{int(row['reps'])}\n" + source
        for mode in range(5):
            result = subprocess.run([exe, '-E', '-'], input=script, text=True,
                                    capture_output=True, check=True, timeout=30,
                                    env=dict(os.environ, V9=str(mode)))
            values = result.stdout.split()
            if len(values) != 6 or values[:2] != [row['warm'], row['checksum']]:
                raise ValueError(name)
            print(name, mode, *values[3:], sep=',')
