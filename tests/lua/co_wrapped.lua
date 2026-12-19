-- Use the same worker and iteration count as co_empty.
local yield = coroutine.yield
local run = coroutine.wrap(function()
  for i=1,200000 do yield() end
  return 42
end)
for i=1,200000 do
  local v = run()
  assert(v == nil)
end
local result = run()
assert(result == 42)
return result
