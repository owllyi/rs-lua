"""Check that only the diagnostic CLI emits counters and fallback is observable."""
from pathlib import Path
import subprocess
import sys

source = """
local function pair(a,b) return a+b,a-b end
local s=string.rep('a',100)
local total=0
for i=1,100 do
  local a,b=pair(i,1)
  total=total+a-b
end
for i=1,#s do
  if s:sub(i,i)=='a' then total=total+1 end
end
assert(total==300)
print(total)
"""
for index,path in enumerate(sys.argv[1:]):
    r=subprocess.run([Path(path).resolve(),"-E","-e",source],capture_output=True,check=True)
    assert r.stdout==b"300\n"
    if index<2:
        assert not r.stderr
        continue
    counters={}
    for line in r.stderr.decode().splitlines():
        prefix,kind,name,value=line.split(",")
        assert prefix=="vm"
        counters[kind,name]=int(value)
    assert counters["event","NumericSelfSkip"]==1
    assert counters["event","PrefixReturn"]==100
    assert counters["dispatch","SELF"]==100
    assert counters["prefix_attempt","SUB"]==100
assert len(sys.argv)==4
