local function test(lo,hi,step,seed)
  local x=seed
  for i=lo,hi,step do x=x+i end
  local function plus(a,b) return a+b end
  local y=seed
  for i=lo,hi,step do y=plus(y,i) end
  local z=seed
  local function visit(i) z=z+i return z end
  local res=seed
  for i=lo,hi,step do res=visit(i) end
  assert(x==y and x==z and z==res)
  print(x,math.type(x))
end
for _,n in ipairs{0,1,255,256,257,1024,1025,10003} do
  test(1,n,1,math.maxinteger-5)
  test(n,-100,-3,math.mininteger)
  test(-n,n,2,17)
end
test(1,4096,1,0.5)
test(1,4096,0.5,0)
test(math.maxinteger-3000,math.maxinteger,1,1)
test(math.mininteger+3000,math.mininteger,-1,2)
local ticks=0
debug.sethook(function() ticks=ticks+1 end,"",17)
test(1,3000,1,0)
debug.sethook()
print(ticks)
local count=0
local function f(a,b) count=count+1 return a+b end
local s=0
for i=1,4096 do s=f(s,i) end
assert(count==4096)
local function make()
  local z=0
  return function(i) z=z+i return z end
end
local closed=make()
local r=0
for i=1,4096 do r=closed(i) end
assert(s==r)
