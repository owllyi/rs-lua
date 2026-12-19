collectgarbage("incremental")
local roots = {}
for i=1,20000 do
  local v = {i}
  roots[i] = i%2 == 0 and {v,i} or {i,v}
end
for _=1,40 do collectgarbage("collect") end
local sum = 0
for i,v in ipairs(roots) do
  local k = 1+i%2
  assert(v[k][1] == i and v[3-k] == i)
  sum = sum + v[k][1]
end
return sum
