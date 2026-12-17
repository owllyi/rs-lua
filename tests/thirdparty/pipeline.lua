-- Process a deterministic batch of JSON events through a coroutine.
-- m is the codec supplied by the third-party benchmark driver.
local events = {}
local expected = 0
for i=1,96 do
  local item = {id=i, key="account-"..(i%12), amount=i*3, active=i%5~=0}
  events[i] = m.encode(item)
  if item.active then expected = expected + item.amount end
end

local function produce()
  for i,wire in ipairs(events) do
    local row = m.decode(wire)
    assert(row.id==i and row.key=="account-"..(i%12))
    if row.active then coroutine.yield(row.key, row.amount) end
  end
end

local function work()
  local totals = {}
  for key,amount in coroutine.wrap(produce) do
    totals[key] = (totals[key] or 0) + amount
  end
  local rows = {}
  for key,amount in pairs(totals) do
    rows[#rows+1] = {key=key, amount=amount}
  end
  table.sort(rows, function(a,b) return a.key<b.key end)
  local result = m.decode(m.encode(rows))
  local sum = 0
  assert(#result==12)
  for i,row in ipairs(result) do
    assert(row.key==rows[i].key and row.amount==totals[row.key])
    sum = sum + row.amount
  end
  assert(sum==expected)
  return sum
end
