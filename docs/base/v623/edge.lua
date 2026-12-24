for _,mode in ipairs({'generational','incremental'}) do
 collectgarbage(mode)
 local calls=0
 local t=setmetatable({},{__newindex=function(o,k,v) calls=calls+1 rawset(o,k,v) end})
 local keys={0,-1,-4,-7,math.mininteger,math.maxinteger,2^40,1,2}
 for _,k in ipairs(keys) do t[k]=1 end
 collectgarbage('collect')
 for i=1,1000 do
  for _,k in ipairs(keys) do t[k]={i,k} end
  collectgarbage('step',1)
  for _,k in ipairs(keys) do assert(t[k][1]==i and t[k][2]==k) end
 end
 assert(calls==#keys)
 for _,k in ipairs(keys) do t[k]=nil t[k]=false assert(t[k]==false) end
 assert(calls==2*#keys)
end
print("ok")
