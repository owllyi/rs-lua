for _,mode in ipairs{"incremental","generational"} do
  collectgarbage(mode)
  local target={}
  local proxy=setmetatable({}, {__newindex=target})
  for i=1,4096 do
    proxy[i]={x=i}
    proxy["name"..i]=i
    if i%100==0 then collectgarbage("step") end
  end
  collectgarbage()
  for i=1,4096 do
    assert(target[i].x==i and target["name"..i]==i)
    target[i]=false
    target[i]=nil
  end
  local obj=setmetatable({p=false},{__newindex=function(t,k,v)
    coroutine.yield(k)
    rawset(t,k,v)
  end})
  local co=coroutine.create(function() obj.p=true obj.q=27 return obj.q end)
  local ok,k=coroutine.resume(co)
  assert(ok and k=="q" and obj.p)
  local done,v=coroutine.resume(co)
  assert(done and v==27)
  local loop={}
  setmetatable(loop,{__newindex=loop})
  assert(not pcall(function() loop.x=1 end))
  assert(not pcall(function() target[0/0]=1 end))
  assert(not pcall(function() target[nil]=1 end))
end
print("ok")
