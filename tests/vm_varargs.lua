-- Preserve argument identities and nil holes across both VARARG layouts.
local function indexed(first, ...v)
  assert(first == v[1] and v.n == 4)
  assert(v[1.0] == first and v[2] == nil and v[3] == first)
  assert(v[0] == nil and v[1.5] == nil and v["1"] == nil)
  assert(v[math.maxinteger] == nil and v[math.mininteger] == nil)
  local a,b,c,d,e = ...
  assert(a == first and b == nil and c == first and d == nil and e == nil)
  return ...
end
local function materialized(first, ...v)
  v.n, v[2], v[3], v[5] = 6, first, nil, first
  collectgarbage()
  local a,b,c,d,e,f,g = ...
  assert(a == first and b == first and e == first)
  assert(c == nil and d == nil and f == nil and g == nil)
  return v, ...
end
local function invalid(n, ...v)
  v.n = n
  return ...
end
for _, mode in ipairs{"incremental", "generational"} do
  collectgarbage(mode)
  local o = {}
  local x = table.pack(indexed(o, o, nil, o, nil))
  assert(x.n == 4 and x[1] == o and x[2] == nil and x[3] == o and x[4] == nil)
  local y = table.pack(materialized(o, o, nil, o, nil))
  collectgarbage()
  assert(y.n == 7 and y[1].n == 6)
  for i=1,6 do assert(y[i+1] == y[1][i]) end
  for _,n in ipairs{-1, 2.0, "2", false, math.maxinteger} do
    local ok, msg = pcall(invalid, n, o)
    assert(not ok and msg:find("vararg table has no proper 'n'", 1, true))
  end
  assert(table.pack().n == 0 and table.pack(nil, nil).n == 2)
end
