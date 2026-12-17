"""Run paired CPU trials with official and Rust Lua executable paths."""
import csv
import os
import statistics
import subprocess
import sys

cases = {
    "add": "s=s+i",
    "branch": "if i%2==0 then s=s+i end",
    "array": "s=s+a[i&3]",
    "mask": "s=s+(i&3)",
    "fixed_index": "s=s+a[1]",
    "dynamic_index": "s=s+a[key]",
    "abs_control": "s=s+abs(-i)",
    "while_add": "s=s+i i=i+1",
    "field": "s=s+a.x",
    "write": "a.x=i s=s+a.x",
    "lua_call": "s=s+identity(i)",
    "c_call": "s=s+abs(i)",
    "byte": "s=s+byte(str,2)",
    "sub": "s=s+#sub(str,2,5)",
    "pattern": "s=s+#match(str,'%d+')",
    "new_table": "local t={i,i} s=s+t[1]",
    "new_table_gc_off": "local t={i,i} s=s+t[1]",
}
setup = """
local abs, byte, sub, match = math.abs,string.byte,string.sub,string.match
local function identity(x) return x end
local str='abc123def'
local a={[0]=1,2,3,4,x=8}
local key=1
local s=0
collectgarbage()
"""
os.sched_setaffinity(0, {min(os.sched_getaffinity(0))})
writer = csv.writer(sys.stdout, lineterminator="\n")
writer.writerow(["case","pair","iterations","c","rs","checksum"])
for name, body in cases.items():
    n = 200000 if name.startswith("new") or name == "pattern" else 1500000
    code = setup + ("collectgarbage('stop')" if name.endswith("off") else "")
    loop = f"local i=1 while i<={n} do" if name == "while_add" else f"for i=1,{n} do"
    code += f" local t=os.clock() {loop} {body} end print(os.clock()-t,s)"
    ratios = []
    for i in range(14):
        pair = {}
        for j in ((1,2) if i%2 else (2,1)):
            pair[j] = subprocess.check_output([sys.argv[j], "-E", "-e", code],
                                              text=True, timeout=10).split()
        assert pair[1][1] == pair[2][1]
        if i >= 2:
            writer.writerow([name,i-1,n,pair[1][0],pair[2][0],pair[1][1]])
            ratios.append(float(pair[2][0])/float(pair[1][0]))
    print(name, round(statistics.median(ratios),3), file=sys.stderr)
