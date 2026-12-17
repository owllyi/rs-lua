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
