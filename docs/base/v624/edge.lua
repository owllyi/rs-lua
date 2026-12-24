for _,mode in ipairs{'incremental','generational'} do
 collectgarbage(mode)
 local t=table.create(0,1024)
 for i=1,900 do t[-i]={i} end
 for i=1,900 do t[-i]=nil end
 collectgarbage('collect')
 for i=1,900 do t[-i]={i} collectgarbage('step',1) end
 for i=1,900 do assert(t[-i][1]==i) end
 local n=0
 local mt={}
 setmetatable(t,mt)
 t[-999]=1
 t[-999]=nil
 mt.__newindex=function(self,k,v)
   n=n+1
   for j=1,3000 do rawset(self,-j,j) end
   collectgarbage('collect')
   rawset(self,k,v)
 end
 t[-999]=false
 assert(n==1 and t[-999]==false)
 local target={}
 mt.__newindex=target
 t[-5000]=42
 assert(target[-5000]==42 and rawget(t,-5000)==nil)
end
print('ok')
