local function step(x,i) return x+i end
local x = 0
for i=1,2000000 do x = step(x,i) end
return x
