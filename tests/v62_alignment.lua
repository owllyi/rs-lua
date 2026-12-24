local key=string.rep("k",100)
local a={x=1,[key]=2,[0]=3,[-17]=4,[1.5]=5}
local b=setmetatable({}, {__index=a})
local t=setmetatable({}, {__index=b})
assert(t.x==1 and t[key]==2 and t[-0.0]==3 and t[-17.0]==4 and t[1.5]==5)
assert(t[nil]==nil and t[0/0]==nil)
a.x=9
assert(t.x==9)
local calls=0
getmetatable(b).__index=function(self,k)
  assert(self==b and k=="m")
  calls=calls+1
  coroutine.yield(k)
  return function(obj,x) assert(obj==t); return x end
end
local co=coroutine.create(function() return t:m(42) end)
local ok,v=coroutine.resume(co)
assert(ok and v=="m")
collectgarbage()
getmetatable(b).__index={m=function() error("stale") end}
ok,v=coroutine.resume(co)
assert(ok and v==42 and calls==1)
local saved=string.probe
string.probe=function(s) return #s end
assert(("abc"):probe()==3)
string.probe=function(s) return s end
assert(("abc"):probe()=="abc")
string.probe=saved
assert(not pcall(function() return ("x"):probe() end))
local cycle={}
setmetatable(cycle,{__index=cycle})
assert(not pcall(function() return cycle.x end))
print("ok")
