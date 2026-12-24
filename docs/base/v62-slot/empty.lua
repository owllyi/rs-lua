local v=0
local t=os.clock()
for i=1.0,5000000.0 do v=i end
assert(v==5000000)
print(math.tointeger(v),string.format("%.6f",os.clock()-t))
