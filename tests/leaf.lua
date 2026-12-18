local function second(a,b) return b end
local function add(a) return a+1 end
local function int() return -21 end
local function float() return 42.0 end
for _,reload in ipairs{false,true} do
  if reload then
    second,add,int,float = load(string.dump(second)),load(string.dump(add)),
      load(string.dump(int)),load(string.dump(float))
  end
  local obj=setmetatable({}, {__add=function(x,y) assert(y==1) return x end})
  local v=second(false,obj)
  assert(rawequal(v,obj) and second(1)==nil and second(1,2,3)==2)
  local a,b=second(1,2)
  assert(a==2 and b==nil)
  assert(add(obj)==obj and add(math.maxinteger)==math.mininteger)
  assert(add(1.5)==2.5 and add("4")==5 and not pcall(add,{}))
  local i,f=int(),float()
  assert(math.type(i)=='integer' and i==-21 and math.type(f)=='float' and f==42)
  local calls=0
  debug.sethook(function()
    if debug.getinfo(2,'f').func==second then calls=calls+1 end
  end,'c')
  local r=second(1,2)
  debug.sethook()
  assert(r==2 and calls==1)
end
print('leaf OK')
local function exercise(id,plus,pair)
  local sum=0
  for i=1,10000 do sum=sum+id(i) end
  assert(sum==50005000)
  sum=0
  for i=10000,1,-1 do sum=sum+plus(i) end
  assert(sum==50015000)
  sum=0
  for i=1,10000 do sum=sum+pair(i,1) end
  assert(sum==50015000)
  sum=0
  for i=1,100 do
    sum=sum+id(i)
    if i==50 then id=plus end
  end
  assert(sum==5100)
end
local function identity(x) return x end
local function pair(a,b) return a+b end
exercise(identity,add,pair)
load(string.dump(exercise,true))(identity,add,pair)
local n=0
debug.sethook(function()
  if debug.getinfo(2,'f').func==identity then n=n+1 end
end,'c')
exercise(identity,add,pair)
debug.sethook()
assert(n==10050)
print('loop OK')

-- Alternate frame widths and compare optimized calls with a hooked run.
local cases=0
for _,body in ipairs{"a","b","a+b","a+1","a-1","42","3.0","a*2"} do
  for _,args in ipairs{"i,1","1,i","i,i","i,v","v,i"} do
    local src=("local function f(a,b) return %s end " ..
      "return function(n,v) local x=0 for i=1,n do x=x+f(%s) end return x end"):format(body,args)
    local run=assert(load(src))()
    for _,n in ipairs{0,1,31,32,33,34,97,1025} do
      for _,v in ipairs{7,math.maxinteger,2.5} do
        local x=run(n,v)
        debug.sethook(function() end,"",1)
        local y=run(n,v)
        debug.sethook()
        assert(x==y and math.type(x)==math.type(y),src)
        cases=cases+1
      end
    end
  end
end
print(cases,'hook comparisons OK')

local function captured()
  local k=1
  local function plus(x) return x+k end
  local sum=0
  for i=1,1000 do sum=sum+plus(i) end
  assert(sum==501500)
  k=2
  sum=0
  for i=1,1000 do sum=sum+plus(i) end
  assert(sum==502500)
  -- A changing upvalue must never be frozen at block entry.
  sum=0
  for i=1,1000 do
    sum=sum+plus(i)
    k=k+1
  end
  assert(sum==1002000)
  k=setmetatable({}, {__add=function(a,b) assert(b==k) return a+3 end})
  local r=plus(5)
  assert(r==8)
  k=4
  return plus
end
local closed=captured()
local sum=0
for i=1,1000 do sum=sum+closed(i) end
assert(sum==504500)
local fresh=load(string.dump(closed,true))
debug.setupvalue(fresh,1,8)
sum=0
for i=1,1000 do sum=sum+fresh(i) end
assert(sum==508500)
print('upvalue OK')

-- Both argument orders, signed wraparound and repeated sources.
do
  local function add(a,b) return a+b end
  local function reverse(a,b) return b+a end
  local x=math.maxinteger
  for i=1,4096 do x=add(x,i) end
  assert(x==math.maxinteger+8390656)
  for i=4096,1,-1 do x=reverse(x,i) end
  assert(x==math.maxinteger+16781312)
  for i=1,128 do x=add(x,x) end
  assert(x==0)
end

-- An accumulator must commit only successful additions to the captured cell.
do
  local n = math.maxinteger
  local function add(i) n=n+i; return n end
  local function read() return n end
  assert(add(1)==math.mininteger and read()==math.mininteger)
  n=0
  for i=1,1000 do assert(add(i)==i*(i+1)//2) end
  local calls=0
  debug.sethook(function(event)
    if event=="call" and debug.getinfo(2,"f").func==add then calls=calls+1 end
  end,"c")
  assert(add(1)==500501)
  debug.sethook()
  assert(calls==1)
  local obj=setmetatable({}, {__add=function(a,b) assert(a==500501); return 42 end})
  assert(add(obj)==42 and read()==42)
  assert(not pcall(add,{}) and read()==42)
  assert(add(0.5)==42.5)
end
local function accumulator()
  local n=0
  return function(i) n=n+i; return n end
end
local add=accumulator()
for i=1,1000 do assert(add(i)==i*(i+1)//2) end

-- A failed constant operation after a leaf must never replay its side effects.
do
  local count = 0
  local function bump(n) count = count + n; return count end
  local function exercise(x)
    bump(1)
    local n, padding = bump(2)
    local r = x % 7
    return n, padding, r, x // 3
  end
  local n, padding, r, q = exercise(-8)
  assert(n == 3 and padding == nil and r == 6 and q == -3)
  local obj = setmetatable({}, {
    __mod = function(_, k) return coroutine.yield(k) end,
    __idiv = function(_, k) return coroutine.yield(k) end,
  })
  local co = coroutine.create(exercise)
  local ok, key = coroutine.resume(co, obj)
  assert(ok and key == 7 and count == 6)
  ok, key = coroutine.resume(co, 12)
  assert(ok and key == 3 and count == 6)
  ok, n, padding, r, q = coroutine.resume(co, 13)
  assert(ok and n == 6 and padding == nil and r == 12 and q == 13 and count == 6)
  local function fail(x) bump(1); return x // 0 end
  local success, err = pcall(fail, 1)
  assert(not success and err:find("zero") and count == 7)
end
