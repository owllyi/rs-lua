for _,mode in ipairs{"incremental","generational"} do
  collectgarbage(mode)
  local log={}
  local t=setmetatable({false,2,3,4},{__newindex=function(a,k,v)
    log[#log+1]=k
    rawset(a,k,v)
  end})
  t[1]=nil
  t[1]=false
  t[1.0]=12
  t[2.0]=nil
  t[2.0]={v=42}
  assert(#log==2 and log[1]==1 and log[2]==2)
  collectgarbage("collect")
  for i=1,5000 do
    local k=i%4+1
    t[k]={id=i}
    if i%73==0 then collectgarbage("step") end
  end
  collectgarbage("collect")
  for i=4997,5000 do assert(t[i%4+1].id==i) end
  for _,k in ipairs{0,-1,math.mininteger,math.maxinteger,3.5} do
    t[k]=19
    t[k]=t[k]+1
    assert(t[k]==20)
  end
end
print("ok")
