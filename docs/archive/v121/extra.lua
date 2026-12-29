local function store(t,v) t.amount=v end
local function check()
 local n=0
 local mt={__newindex=function(t,k,v)if k=="amount" then n=n+1 end;rawset(t,k,v)end}
 for i=1,180 do
  local t=setmetatable({},mt)
  store(t,i);store(t,i+1);assert(t.amount==i+1)
  for j=1,i do t['key'..j]=j end
  store(t,-i);assert(t.amount==-i)
  store(t,nil);store(t,i*2);assert(t.amount==i*2)
  store(t,{});collectgarbage('step');assert(type(t.amount)=='table')
 end
 assert(n==360)
 local type0=type
 local function classify(v) return (type(v)) end
 for i=1,500 do
  assert(classify(i)=='number' and classify({})=='table' and classify(nil)=='nil')
  if i%27==0 then collectgarbage() end
 end
 type=function(x) return 72 end;assert(classify(1)==72);type=type0
 local f,t=ipairs({false,true})
 local i,v=f(t,0);assert(i==1 and v==false)
 for j=1,100 do
  local co=coroutine.create(function()
   local s=0
   for k,x in ipairs{1,2,3} do s=s+x;coroutine.yield(s) end
  end)
  for _,want in ipairs{1,3,6} do local ok,x=coroutine.resume(co);assert(ok and x==want) end
 end
 local b=load(string.dump(function(t) local s=0;for i,x in ipairs(t) do s=s+x end;return s end))
 assert(b({1,3,5})==9)
end
for _,g in ipairs{'incremental','generational'} do collectgarbage(g);check() end
print('OK')
