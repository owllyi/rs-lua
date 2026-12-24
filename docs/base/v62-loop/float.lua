local n=0
local start=os.clock()
for i=1.0,2000000.0,1.0 do n=n+i end
assert(n==2000001000000)
print(math.tointeger(n),string.format("%.6f",os.clock()-start))
