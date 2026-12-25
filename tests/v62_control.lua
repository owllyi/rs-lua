-- Preserve the two arithmetic loop bodies with a scalable trip count.
local n = tonumber(arg[1])
if arg[2] == "sum" then
  local s = 0
  for i=1,n do s = s+i end
  assert(s==n*(n+1)//2)
else
  local values = {}
  local x = 0
  for i=1,256 do values[i] = i end
  for pass=1,n do
    for j=1,256 do x=x+values[j] end
  end
  assert(x==n*32896)
end
