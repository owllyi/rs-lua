local x=0
local start=os.clock()
for i=1,8000000 do x=x~i end
local elapsed=os.clock()-start
assert(x==8000000)
print(x,string.format("%.6f",elapsed))
