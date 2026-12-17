local function nest(n)
  if n == 0 then
    local top,cap = T.stacklevel()
    assert(cap >= top)
    return top
  end
  return 0 + nest(n-1)
end
local base
for i=1,65 do
  local top = nest(0)
  base = base or top
  assert(top == base)
  if i == 65 then break end
  assert(nest(256)>base)
  local ok = pcall(function() return table.unpack({},1,2000000) end)
  assert(not ok)
  collectgarbage()
end
