local k,n=...; local native=require("bench").pass
local function identity(x) return x end
local function empty(x) end
local f=({lua=identity,native=native,abs=math.abs,empty=empty})[k]
if k=='pass' or k=='copy' or k=='none' then f=assert(package.loadlib('./probe.so',k)) end
local function run(n)
 local sum=0
 if f then
  if k=='empty' or k=='none' then for i=1,n do f(i) end return 0 end
  for i=1,n do sum=sum+f(i) end
  return sum
 end
 local y,r=coroutine.yield,coroutine.resume
 local co=coroutine.create(function(x)
  if k=='zero' then for i=1,n do y() end
  elseif k=='in' then for i=1,n do sum=sum+x x=y() end
  elseif k=='both' then for i=1,n do x=y(x) end
  elseif k=='many' then for i=1,n do x=y(x,nil,false,i) end
  elseif k=='global' then for i=1,n do coroutine.yield(i) end
  elseif k=='batch' then for i=1,n do sum=sum+i if i%8==0 then y() end end
  elseif k=='each' then for i=1,n do sum=sum+i if i%1==0 then y() end end
  else for i=1,n do y(i) end end
 end)
 if k=='zero' or k=='batch' or k=='each' then
  for i=1,k=='batch' and n//8 or n do if not r(co) then error(i) end end
 elseif k=='in' then for i=1,n do if not r(co,i) then error(i) end end
 elseif k=='both' then for i=1,n do local ok,x=r(co,i) sum=sum+x end
 elseif k=='many' then for i=1,n do local ok,x,b,c,d=r(co,i) if b~=nil or c~=false or d~=x then error(i) end sum=sum+x end
 elseif k=='global' then for i=1,n do local ok,x=coroutine.resume(co) assert(ok and x==i) sum=sum+x end
 elseif k=='assert' then for i=1,n do local ok,x=r(co) assert(ok and x==i) sum=sum+x end
 else for i=1,n do local ok,x=r(co) if not ok or x~=i then error(i) end sum=sum+x end end
 assert(r(co) and coroutine.status(co)=='dead')
 return sum
end
run(80)
collectgarbage()
local t=os.clock()
local v=run(n)
local dt=os.clock()-t
assert(v==((k=='none' or k=='empty' or k=='zero') and 0 or n*(n+1)//2))
print(dt,v)
