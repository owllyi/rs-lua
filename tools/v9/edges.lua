-- Cross the chain budget immediately before reentry and errors.
local count = 0
for _,n in ipairs{1,7,8,31,32,33,63,64,65,512} do
  local fn = assert(load("return function(x, f) "..string.rep("x=x+1;",n).." return f(x),x end"))()
  local function check(x)
    local a = {}
    for j=1,4096 do a[j]=j end
    assert(select("#",table.unpack(a))==4096)
    collectgarbage("collect")
    return x+3
  end
  local a,b = fn(1,check)
  assert(a==n+4 and b==n+1)
  local mt = {__add=function(x,y) count=count+1 return x.v+y end}
  assert(fn(setmetatable({v=1},mt),check)==a)
  assert(fn(1.5,check)==n+4.5)
  assert(not pcall(fn,1,error))
  local co=coroutine.create(fn)
  local ok,v=coroutine.resume(co,1,coroutine.yield)
  assert(ok and v==n+1)
  local success,c,d=coroutine.resume(co,77)
  assert(success and c==77 and d==n+1)
  local events=0
  debug.sethook(function() events=events+1 end,"",1)
  assert(fn(1,math.abs)==n+1)
  debug.sethook()
  print(n,events)
end
assert(count==10)
