collectgarbage("incremental")
local roots = {}
for i=1,20000 do roots[i] = {i,-i} end
for _=1,80 do collectgarbage("collect") end
local sum = 0
for i,v in ipairs(roots) do
  assert(v[1] == i and v[2] == -i)
  sum = sum + v[1]
end
return sum
