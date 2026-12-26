-- Private rows. No reference escapes the ring or is compared for identity.
local live, n = assert(tonumber(arg[1])), assert(tonumber(arg[2]))
local fresh = arg[3] == "fresh"
collectgarbage("generational")
local ring = table.create(live, 0)
collectgarbage("collect")
collectgarbage("count")
local sum = 0
local start = os.clock()
for i=1,n do
  local k = (i-1)%live+1
  local row = ring[k]
  if fresh or row == nil then row = {id=0, cost=0} end
  row.id, row.cost = i, i%101
  ring[k] = row
  sum = sum + row.id + row.cost
end
local elapsed = os.clock()-start
collectgarbage("count")
collectgarbage("collect")
collectgarbage("count")
for k=1,live do
  assert(ring[k].id == n-live+k and ring[k].cost == (n-live+k)%101)
end
print(sum, string.format("%.6f",elapsed))
