-- A fixed callback may ignore trailing arguments supplied by its caller.
local function add(x, y) return x+y end
local sum=0
for i=1,600000 do
  sum=sum+add(i,7,i,8)
end
return sum
