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


def event_stages(pipeline):
    """Replay the same 96 events with and without per-event JSON parsing."""
    events = [dict(id=i, key=f"account-{i % 12}", amount=i * 3, active=i % 5 != 0)
              for i in range(1, 97)]
    frames = [json.dumps(row, separators=(",", ":")) for row in events]
    expected = sum(row["amount"] for row in events if row["active"])
    prefix = "local events = {\n" + ",\n".join(f"[=[{s}]=]" for s in frames)
    prefix += f"\n}}\nlocal expected = {expected}\n"
    start = "local function produce()"
    read = "local row = m.decode(wire)"
    if pipeline.count(start) != 1 or pipeline.count(read) != 1:
        raise ValueError("pipeline producer changed, review the event fixtures")
    body = pipeline[pipeline.index(start):]
    replay = "for i,wire in ipairs(events) do events[i] = m.decode(wire) end\n"
    prepared = prefix + replay + body.replace(read, "local row = wire")
    roundtrip = "local result = m.decode(m.encode(rows))"
    if prepared.count(roundtrip) != 1:
        raise ValueError("pipeline result changed, review the event fixtures")
    return {"events": prefix + body,
            "replay": prepared,
            "aggregate": prepared.replace(roundtrip, "local result = rows")}
