"""Shared JSON round-trip and deterministic decode workloads."""
import json

JSON = """
local rows={}
for i=1,32 do rows[i]={id=i,active=i%2==0,name="item-"..i,counts={1,i,3}} end
local function work()
  local decoded=m.decode(m.encode(rows))
  local total=0
  for i,r in ipairs(decoded) do
    assert(r.id==i and r.name=="item-"..i and r.active==(i%2==0) and r.counts[2]==i)
    total=total+r.id
  end
  assert(total==528)
  return total
end
"""


def fixed_decode():
    rows = [dict(id=i, active=i%2==0, name=f"item-{i}", counts=[1,i,3])
            for i in range(1,33)]
    payload = json.dumps(rows, separators=(",", ":"))
    body = JSON[JSON.index("local function work()"):].replace("m.encode(rows)", "payload")
    return f"local payload=[=[{payload}]=]\n" + body
