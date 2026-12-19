local function run()
  local i, s = 0, 0
  local a = {[0]=1,2,3,4}
  while i<3000 do
    i=i+1
    s=s+a[i&3]
  end
  assert(s==7500)
  local visits = 0
  local proxy = setmetatable({}, {__index=function(_,k)
    visits=visits+1
    assert(k==visits)
    return k
  end})
  i,s=0,0
  while i<400 do
    i=i+1
    s=s+proxy[i]
  end
  assert(s==80200 and visits==400)
  local t = {x=0}
  i=0
  while i<100 do
    t.x=t.x+1
    i=i+1
    if i==72 then break end
  end
  assert(t.x==72)
  local function counter()
    while i<200 do i=i+1 end
    return i
  end
  assert(counter()==200 and i==200)
  local n=math.maxinteger-2
  i=0
  repeat n=n+1 i=i+1 until i==4
  assert(n==math.mininteger+1)
end
run()
local hits=0
debug.sethook(function() hits=hits+1 end,"",7)
run()
debug.sethook()
assert(hits>0)
local co=coroutine.create(function()
  local i=0
  while i<20 do i=i+1 coroutine.yield(i) end
end)
for i=1,20 do
  local ok,x=coroutine.resume(co)
  assert(ok and i==x)
end
assert(coroutine.resume(co) and coroutine.status(co)=="dead")

-- Counted loops can start with ordinary table updates, then encounter
-- a metamethod or a call halfway through. Never replay completed writes.
local function counted()
  local t = {enabled=true, total=0}
  local hits = 0
  local proxy = setmetatable({[3]=1,[4]=1}, {__index=function(_,i)
    hits=hits+1
    return i
  end})
  for i=4,1,-1 do
    if t.enabled then t.total=t.total+1 end
    t.total=t.total+proxy[i]
  end
  assert(t.total==9 and hits==2)
  local seen=0
  for i=1,500 do
    if t.enabled then seen=seen+1 end
    t.enabled=false
  end
  assert(seen==1)
  local function invert(x)
    if x then return false end
    return true
  end
  assert(invert(nil) and invert(false) and not invert(0) and not invert(''))
end
counted()
debug.sethook(function() end,'',1)
counted()
debug.sethook()

-- Upvalue-backed table reads must see rebinding and __index callbacks.
local cfg={enabled=true,step=3}
local function sum()
  local n=0
  for i=1,100 do
    if cfg.enabled then n=n+cfg.step end
  end
  return n
end
assert(sum()==300)
local misses=0
cfg=setmetatable({enabled=true}, {__index=function(_,k)
  assert(k=='step')
  misses=misses+1
  return 5
end})
assert(sum()==500 and misses==100)
cfg.enabled=false
assert(sum()==0 and misses==100)

-- Falling back after several back edges must not replay a committed write.
local function advance(t, n)
  local i = 0
  while i < n do
    i = i + 1
    t.count = t.count + 1
    if i == n then return t.finish end
  end
end
local function check_exit()
  local t = setmetatable({count=0}, {__index=function(self,k)
    assert(k == "finish" and self.count == 7)
    return coroutine.yield(self.count)
  end})
  local co = coroutine.create(advance)
  local ok, value = coroutine.resume(co, t, 7)
  assert(ok and value == 7 and t.count == 7)
  ok, value = coroutine.resume(co, 42)
  assert(ok and value == 42 and t.count == 7 and coroutine.status(co) == "dead")
end
check_exit()
