local t,a=type,math.abs
assert(t({})=="table" and a(-3)==3 and t(a)=="function")
assert(not pcall(t))
assert(not pcall(a,{}))
local n=0
debug.sethook(function(ev)
  local f=debug.getinfo(2,"f").func
  if f==t or f==a then n=n+1 end
end,"cr")
assert(a(-4)==4 and t(false)=="boolean")
debug.sethook()
assert(n==4)
local co=coroutine.create(function()
  coroutine.yield(t(1))
  return a(-9)
end)
assert(select(2,coroutine.resume(co))=="number")
collectgarbage("collect")
assert(select(2,coroutine.resume(co))==9)
local f=type
type=function(x) return x end
assert(type(9)==9 and f(9)=="number")
type=f
local it=ipairs({})
assert(not pcall(it,{},{}))
local proxy=setmetatable({},{__index=function(_,i)
  if i==1 then return 3 end
  error("stop")
end})
assert(select(2,it(proxy,0))==3)
local ok,msg=pcall(it,proxy,1)
assert(not ok and msg:find("stop"))
assert(select(2,it({5},0))==5)
print("ok")
