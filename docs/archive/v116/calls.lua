local function id(x,y,z)
 assert(y==nil and z==nil)
 return x
end
local function nest(n)
 if n==0 then return id(1) end
 return id(nest(n-1))+1
end
local events=0
debug.sethook(function() events=events+1 end,"cr")
assert(nest(120)==121)
debug.sethook()
assert(events>0)
for _,mode in ipairs{'generational','incremental'} do
 collectgarbage(mode)
 local co=coroutine.create(function()
   for i=1,500 do
     local a,b,c=id(i)
     assert(a==i and b==nil and c==nil)
     assert(id(coroutine.yield(a))==i+1)
   end
 end)
 for i=1,501 do
   local ok,n=coroutine.resume(co,i)
   assert(ok and (i==501 or n==i))
   if i%17==0 then collectgarbage('collect') end
 end
 assert(coroutine.status(co)=='dead')
end
print('OK')
