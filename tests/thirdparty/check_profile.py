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
local t=table.create(0,8)
t.answer=1
local j=0
while j<100 do j=j+1 t.answer=j end
assert(t.answer==100 and t.absent==nil)
local a=setmetatable({}, {__index=function() return 42 end})
assert(a.x==42)
collectgarbage("collect")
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
    assert counters["dispatch","SELF"]==100
    assert counters["dispatch","SUB"]==200  # pair and accumulation
    events = {name:n for (kind,name),n in counters.items() if kind == "event"}
    assert events["StringIndex"] == 100 and events["TableIndex"] >= 100
    assert events["FunctionIndex"] == 1
    assert events["SetHit"] >= 100 and events["GetMiss"] >= 101
    assert events["TableCreate"] > 0 and events["TableScanSlots"] > 0
    assert events["AllocGrowth"] >= events["PeakGrowth"] > 0
    assert events["ShortUpdate"] >= 100 and events["ShortInsert"] >= 1
    assert events["ShortHit"] >= 101
    assert events["ShortHit"] <= events["ShortLookup"]
    assert events["ShortHit"] <= events["ShortProbe"]
    assert events["ShortProbe"] <= events["ShortLookup"] + events.get("ShortLink",0)
assert len(sys.argv)==4
