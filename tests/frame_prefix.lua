local function pair(a,b) return a+b,a-b end
local function relay(...) return ... end
local function results(f,...)
  local a,b,c=f(...)
  assert(a==11 and b==5 and c==nil)
  return relay(f(...))
end
local function exercise()
  local a,b=results(pair,8,3,99)
  assert(a==11 and b==5)
  local function missing(a,b) return a,b end
  assert(select("#",missing(1))==2)
  local x,y=missing(17)
  assert(x==17 and y==nil)
  local writes=0
  local function fallback(v)
    writes=writes+1
    return v+1
  end
  local obj=setmetatable({}, {__add=function()
    assert(debug.getinfo(2,"f").func==fallback)
    return coroutine.yield(13)
  end})
  local co=coroutine.create(function()
    local v=fallback(obj)
    return v+2
  end)
  local ok,v=coroutine.resume(co)
  assert(ok and v==13 and writes==1)
  ok,v=coroutine.resume(co,40)
  assert(ok and v==42 and writes==1)
  assert(not pcall(fallback,{}))
  assert(writes==2)
  local function deep(n)
    local a,b=pair(n,1)
    if n==0 then return a-b end
    return a-b+deep(n-1)
  end
  assert(deep(240)==482)
end
exercise()
debug.sethook(function() end,"cr")
exercise()
debug.sethook()
print("frame prefix OK")

local s="abc"
local mt=debug.getmetatable(s)
local original=mt.__index
local function lookup() return s:sub(2,2) end
local function custom(self,i,j)
  assert(self==s and i==2 and j==2)
  return "custom"
end
for _,mode in ipairs{"incremental","generational"} do
  collectgarbage(mode)
  for i=0,255 do
    local b=string.char(i)
    assert(("!"..b):sub(2,2)==b)
    if i%13==0 then collectgarbage("step",1) end
  end
  assert(lookup()=="b")
  local methods={sub=custom}
  mt.__index=methods
  assert(lookup()=="custom")
  methods.sub=original.sub
  assert(lookup()=="b")
  methods.sub=nil
  assert(not pcall(lookup))
  setmetatable(methods,{__index={sub=custom}})
  assert(lookup()=="custom")
  local hits=0
  mt.__index=function(obj,key)
    assert(obj==s and key=="sub")
    hits=hits+1
    return custom
  end
  assert(lookup()=="custom" and hits==1)
  mt.__index=original
  assert(lookup()=="b")
end
print("method lookup OK")
