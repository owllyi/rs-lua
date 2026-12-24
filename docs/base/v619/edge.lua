local t={1,2}
local hits=0
setmetatable(t,{__newindex=function(a,k,v) hits=hits+1 rawset(a,k,v) end})
t[1]=false
assert(t[1]==false and hits==0)
t[1]=nil
t[1]=42
t[0]=17
t[255]=7
assert(hits==3 and t[0]==17 and t[1]==42 and t[255]==7)
local proxy=setmetatable({},{__newindex=t})
proxy[1]=proxy
assert(t[1]==proxy)
local co=coroutine.create(function()
 local a=setmetatable({},{__newindex=function(a,k,v) coroutine.yield(k) rawset(a,k,v) end})
 a[1]=42
 return a[1]
end)
local ok,k=coroutine.resume(co)
assert(ok and k==1)
ok,k=coroutine.resume(co)
assert(ok and k==42)
for _,mode in ipairs({'incremental','generational'}) do
 collectgarbage(mode)
 collectgarbage('collect')
 for i=1,10000 do
  t[1]={i}
  collectgarbage('step',1)
  assert(t[1][1]==i)
 end
end
assert(not pcall(function() local n=3 n[1]=1 end))
print('ok')
