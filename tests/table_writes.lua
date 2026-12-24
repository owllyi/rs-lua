-- Occupied elements never call __newindex. Even nil-to-nil writes to
-- absent slots must still call it, including through a delegated table.
for _,mode in ipairs{'incremental','generational'} do
  collectgarbage(mode)
  local calls=0
  local t=table.create(128,8)
  for i=1,256 do t[i]=i end
  assert(#t==256)
  for i=256,1,-1 do t[i]=nil assert(#t==i-1) end
  local mt={__newindex=function(a,k,v) calls=calls+1 rawset(a,k,v) end}
  setmetatable(t,mt)
  for i=1,128 do
    t[i]=nil
    t[i]={i}
    t[i]={i+1}
    assert(calls==2*i and #t==i)
  end
  collectgarbage()
  for i=1,128 do t[i]={i+2} end
  for i=1,10 do collectgarbage('step',100) end
  for i=1,128 do assert(t[i][1]==i+2) end
  assert(calls==256)
  local proxy=setmetatable(table.create(128,0),{__newindex=t})
  for i=1,128 do proxy[i]=i assert(t[i]==i and proxy[i]==nil) end
  for i=128,1,-1 do t[i]=nil end
  assert(calls==256 and #t==0)
  -- A short key absent on the proxy may already exist on its delegate.
  rawset(t,"x",false)
  proxy.x=42
  assert(t.x==42 and proxy.x==nil)
  proxy.x=nil
  assert(t.x==nil and calls==256)
  setmetatable(t,nil)
  for i=256,2,-1 do rawset(t,i,i) end
  t[1]=1
  assert(#t==256)
  for i=1,256 do assert(t[i]==i) end
  print(mode,calls,#t)
end

-- Integer operands can address array slots, holes or hash entries.
do
  local function copy(src,dst)
    dst[1]=src[2]
    dst[0]=src[0]
    dst[255]=src[255]
    return dst[1],dst[0],dst[255]
  end
  local function check()
    local src={1,false,[0]="zero",[255]="last"}
    local dst={true}
    local a,b,c=copy(src,dst)
    assert(a==false and b=="zero" and c=="last")
    src[2]=nil
    dst[1]=nil
    local reads,writes=0,0
    setmetatable(src,{__index=function(_,k)
      reads=reads+1
      assert(k==2)
      return coroutine.yield("read")
    end})
    setmetatable(dst,{__newindex=function(t,k,v)
      writes=writes+1
      assert(k==1 and v==17)
      coroutine.yield("write")
      rawset(t,k,v)
    end})
    local co=coroutine.create(function() return copy(src,dst) end)
    local ok,v=coroutine.resume(co)
    assert(ok and v=="read")
    ok,v=coroutine.resume(co,17)
    assert(ok and v=="write")
    ok,a,b,c=coroutine.resume(co)
    assert(ok and a==17 and b=="zero" and c=="last")
    assert(reads==1 and writes==1)
  end
  check()
  debug.sethook(function() end,"",1)
  check()
  debug.sethook()
end

-- Resume a lookup after an ordinary call. The destination may reuse the
-- object or key register, both of which must survive a metamethod miss.
do
  local function read(row, key)
    local x = rawget(row, "object")
    x = x.child
    key = x[key]
    key = key[2]
    return key
  end
  local function check()
    local calls = 0
    local proxy = setmetatable({}, {__index=function(t,k)
      calls = calls + 1
      return coroutine.yield(k)
    end})
    local row = {object=proxy}
    local co = coroutine.create(read)
    local ok,v = coroutine.resume(co,row,"name")
    assert(ok and v=="child")
    for _,k in ipairs{"name",2} do
      ok,v = coroutine.resume(co,proxy)
      assert(ok and v==k)
    end
    ok,v = coroutine.resume(co,42)
    assert(ok and v==42 and calls==3 and coroutine.status(co)=="dead")
    row.object = {child={name={false,17}}}
    assert(read(row,"name")==17)
  end
  check()
  debug.sethook(function() end,"",1)
  check()
  debug.sethook()
end

-- Only the first miss has been probed when protected execution begins.
-- A downstream hit must bypass its handler, including after a yielding miss.
do
  local calls = 0
  local sink = setmetatable({[1]=false}, {__newindex=function(t,k,v)
    calls = calls+1
    coroutine.yield(k)
    rawset(t,k,v)
  end})
  local mid = setmetatable({}, {__newindex=sink})
  local proxy = setmetatable({}, {__newindex=mid})
  local co = coroutine.create(function()
    proxy[1] = 9
    proxy.field = {n=7}
    proxy.field = 13
    return sink[1]+sink.field
  end)
  local ok,v = coroutine.resume(co)
  assert(ok and v=="field" and sink[1]==9 and calls==1)
  collectgarbage("collect")
  ok,v = coroutine.resume(co)
  assert(ok and v==22 and calls==1 and next(proxy)==nil and next(mid)==nil)
end
