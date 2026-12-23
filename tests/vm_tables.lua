-- A forwarded access still performs its raw probe on hop MAXTAGLOOP.
-- Only another metamethod lookup consumes a further iteration.
local function chain(t,n)
  for i=1,n do t=setmetatable({},{__index=t,__newindex=t}) end
  return t
end
local function too_long(ok,msg,which)
  assert(not ok and msg:find("'"..which.."' chain too long; possible loop",1,true),msg)
end
local key = {}
local keys = {"x",1,33,1.5,key,("long"):rep(24),false,-11,2.0}
for _,n in ipairs{1999,2000,2001} do
  local last = {1,2}
  for _,k in ipairs(keys) do last[k]=false end
  local first = chain(last,n)
  for j,k in ipairs(keys) do
    local ok,val=pcall(function() return first[k] end)
    local write,e=pcall(function() first[k]=90+j end)
    if n<=2000 then
      assert(ok and val==false and write and last[k]==90+j, e)
    else
      too_long(ok,val,"__index")
      too_long(write,e,"__newindex")
      assert(last[k]==false)
    end
  end
end

-- Unlike a nonempty slot, a vacant array entry needs a known absence of
-- __newindex. Cache a miss, collect, then invalidate it via a raw write.
local mt={other=true}
local last=setmetatable({1,2},mt)
last[1]=nil
local t=chain(last,2000)
local function write() t[1]=22 end
local function blocked()
  local ok,msg=pcall(write)
  too_long(ok,msg,"__newindex")
  assert(last[1]==nil)
end
blocked()
last[2]=nil
last[2]=6
collectgarbage("collect")
write()
assert(last[1]==22)
last[1]=nil
local calls=0
rawset(mt,"__newindex",function(tab,k,v)
  assert(tab==last and k==1 and v==22)
  calls=calls+1
end)
blocked()
last[1]=22
assert(calls==1 and last[1]==nil)
rawset(mt,"__newindex",nil)
blocked()
last[1]=22
assert(last[1]==22)
last[1]=nil
write()
assert(last[1]==22)

-- The final target can have room for a short key away from its home
-- position. Reuse a preallocated hash without an additional lookup.
local storage={a=1,b=2,c=3,d=4,e=5}
local proxy=chain(storage,2000)
for _,k in ipairs{"f","g","h"} do proxy[k]=k; assert(storage[k]==k) end
local ok,msg=pcall(function() proxy.i=9 end)
too_long(ok,msg,"__newindex")
assert(storage.i==nil)

-- Read/write callbacks can suspend, move the stack and collect. SELF
-- must keep the original receiver, even through a table-valued __index.
for _,mode in ipairs{"incremental","generational"} do
  collectgarbage(mode)
  local sink={}
  local target=setmetatable({},{
    __index=function(self,k)
      assert(self==sink.target)
      return coroutine.yield("read",k)
    end,
    __newindex=function(self,k,v)
      assert(self==sink.target)
      coroutine.yield("write",k,v)
      rawset(self,k,v)
    end
  })
  sink.target=target
  local obj=chain(target,2)
  local co=coroutine.create(function()
    local v=obj:method(9)
    obj.field=v
    obj[3]=obj.field+1
    obj[key]=obj[3]+1
    return obj[key]
  end)
  local ok,op,k=coroutine.resume(co)
  assert(ok and op=="read" and k=="method")
  local function method(self,n) assert(self==obj);return n end
  local arg=method
  for i,name in ipairs{"field",3,key} do
    collectgarbage("collect")
    local success,event,which,v=coroutine.resume(co,arg)
    assert(success and event=="write" and which==name and v==8+i)
    arg=nil
  end
  local finished,v=coroutine.resume(co)
  assert(finished and v==11 and coroutine.status(co)=="dead")
  local env=chain({},2)
  local f=assert(load("foo=42; return foo","=env","t",env))
  assert(f()==42 and env.foo==42 and rawget(env,"foo")==nil)
end

-- Reusing a metatable with cached misses must respect subsequent writes
-- through ordinary assignment, raw insertion, deletion and rehash.
local meta={}
local obj=setmetatable({},meta)
assert(obj.x==nil)
meta.__index={x=11}
assert(obj.x==11)
meta.__index=nil
assert(obj.x==nil)
for i=1,64 do meta["key"..i]=i end
rawset(meta,"__index",function() return 12 end)
assert(obj.x==12)
local own={}
setmetatable(own,own)
assert(own.x==nil)
own.__index={x=13}
assert(own.x==13)
own.__newindex=function(self,k,v) rawset(self,k,v+1) end
own.y=9
assert(own.y==10)
local wide={[1]=5}
wide[0x100000001]=8
assert(wide[1]==5 and wide[0x100000001]==8)

-- In minor mode a new string on an old, untouched table requires
-- a barrier. At the last hop there is no further finish step available.
-- After a direct insertion the owner is remembered and can take a key.
for _,mode in ipairs{"incremental","generational"} do
  local dest={a=1,b=2,c=3,d=4,e=5}
  local first=chain(dest,2000)
  collectgarbage(mode)
  collectgarbage("collect")
  collectgarbage("stop")
  local k="young-key-"..mode
  local ok,msg=pcall(function() first[k]=7 end)
  if mode=="generational" then
    too_long(ok,msg,"__newindex")
    assert(dest[k]==nil)
  else
    assert(ok and dest[k]==7)
  end
  dest[k]=8
  local k2=k.."2"
  first[k2]=9
  collectgarbage("restart")
  collectgarbage("collect")
  assert(dest[k]==8 and dest[k2]==9)
end

-- A live table may already be black while a fresh short key is still
-- white. Sample a fresh chain at each step so previous writes cannot
-- affect the colour or fill the hash. Do not depend on exact step counts.
do
  collectgarbage("incremental")
  local blocked,finished=false,false
  for steps=1,80 do
    collectgarbage("restart")
    local dest={a=1,b=2,c=3,d=4,e=5}
    local first=chain(dest,2000)
    local function attempt(k) first[k]=7 end
    collectgarbage("collect")
    collectgarbage("stop")
    for i=1,steps do
      finished=collectgarbage("step",0)
      if finished then break end
    end
    local k="fresh-short-key-"..steps
    local ok,err=pcall(attempt,k)
    if not ok then
      too_long(ok,err,"__newindex")
      assert(not finished and dest[k]==nil)
      blocked=true
      -- A direct write can finish the insertion and turn the owner gray.
      dest[k]=7
      local nextkey=k.."x"
      first[nextkey]=8
      assert(dest[nextkey]==8)
    end
    assert(dest[k]==7)
    if finished then break end
  end
  collectgarbage("restart")
  collectgarbage("collect")
  assert(blocked and finished)
end

do  -- A false hit must not invoke __index, even across wide integer keys.
  local hits = 0
  local t = setmetatable({false, 2, field = false}, {__index = function(self, k)
    hits = hits + 1
    return coroutine.yield(k)
  end})
  local big = 0x100000001
  rawset(t, big, 31)
  rawset(t, -0xffffffff, 32)
  assert(t[1] == false and t[1.0] == false and t.field == false)
  assert(t[big] == 31 and t[-0xffffffff] == 32 and rawget(t,1) == false)
  local co = coroutine.create(function()
    local a = t[3]
    local b = t.missing
    local c = t[big + 1]
    return a + b + c
  end)
  local ok, k = coroutine.resume(co)
  assert(ok and k == 3)
  ok, k = coroutine.resume(co, 10)
  assert(ok and k == 'missing')
  ok, k = coroutine.resume(co, 20)
  assert(ok and k == big + 1)
  ok, k = coroutine.resume(co, 30)
  assert(ok and k == 60 and hits == 3)
end
