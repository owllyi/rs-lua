local mode, n = arg[1], tonumber(arg[2]) or 1500000
local function pair(x, y) return x+y, x-y end
local start, total = os.clock(), 0
if mode == "nilslots" then
  for i=1,n do
    local a,b,c,d,e,f,g,h,j,k,l,m
    assert(a == nil and m == nil)
    a,m = i,i
    total = total + m
  end
elseif mode == "frames" then
  for i=1,n do
    local a,b = pair(i,1)
    total = total + a - b
  end
else error(mode) end
print(total, os.clock()-start)
