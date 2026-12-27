local function f(x) return x end
local v=1
for i=1,10000 do v=f(v) end
assert(v==1)
