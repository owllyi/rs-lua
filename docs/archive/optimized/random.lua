math.randomseed(418,501)
for _,mode in ipairs{"generational","incremental"} do
 collectgarbage(mode)
 local t,ref=table.create(300),{}
 for i=1,20000 do
  local n=#ref
  if n==0 or (n<400 and math.random(100)<=51) then
   local p=math.random(1,n+1)
   local v={i}
   for j=n,p,-1 do ref[j+1]=ref[j] end
   ref[p]=v
   table.insert(t,p,v)
  else
   local p=math.random(1,n)
   assert(table.remove(t,p)==ref[p])
   for j=p,n-1 do ref[j]=ref[j+1] end
   ref[n]=nil
  end
  assert(#t==#ref)
  if i%101==0 then collectgarbage("step",64) end
  for j=1,#ref do assert(rawequal(ref[j],t[j])) end
 end
 print(mode,#ref)
end
