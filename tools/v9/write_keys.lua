-- Compare the same key through alternate representations and deleted slots.
for _, mode in ipairs{"incremental", "generational"} do
  collectgarbage(mode)
  local calls, t = 0, {}
  setmetatable(t, {__newindex=function(a,k,v)
    calls = calls + 1
    rawset(a,k,v)
  end})
  for i=1,2048 do
    t[i] = i
    t[i+0.0] = -i
    t["k"..i] = {i}
    if i%64==0 then collectgarbage("step",1) end
  end
  assert(calls==4096)
  for i=1,2048 do
    assert(t[i]==-i and t["k"..i][1]==i)
    t[i],t["k"..i]=nil,nil
    t[i+0.0],t["k"..i]=i,i
  end
  assert(calls==8192)
  t.field=0
  t["fi".."eld"]=nil
  t.field=1
  assert(calls==8194 and t.field==1)
  collectgarbage("collect")
  for i=1,2048 do assert(t[i]==i and t["k"..i]==i) end
end
