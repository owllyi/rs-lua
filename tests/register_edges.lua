-- Reuse slots after closing a local and after collecting its former contents.
local closed = 0
local mt = {__close = function(t) closed = closed + t.n end}
for i = 1, 300 do
  local guard <close> = setmetatable({n=i}, mt)
  do
    local a,b,c,d = {}, "hello"..i, function() end, {}
    assert(a ~= d and b and c)
  end
  local a,b,c,d
  if i % 30 == 0 then collectgarbage() end
  assert(a == nil and b == nil and c == nil and d == nil)
end
assert(closed == 45150)
local function pair(x,y) return x+y,x-y end
local function relay(...) return pair(...) end
local a,b,c = relay(9,2)
assert(a == 11 and b == 7 and c == nil)
local obj = setmetatable({}, {__add=function() coroutine.yield(42) return 5 end,
                              __sub=function() return 3 end})
local co = coroutine.create(function() local x,y = pair(obj,1) return x,y end)
local ok,v = coroutine.resume(co)
assert(ok and v == 42)
local done,x,y = coroutine.resume(co)
assert(done and x == 5 and y == 3)
-- A prefix write must not replay if a following operation needs a callback.
local calls = 0
local function checked(x)
  calls = calls + 1
  local v = x + 1
  return v, calls
end
local function nested(x)
  local a,b = checked(x)
  return b,a
end
for i=1,100 do
  local count,value = nested(i)
  assert(count == i and value == i+1)
end
local sentinel = {}
local bad = setmetatable({}, {__add=function() error(sentinel) end})
local success,reason = pcall(nested,bad)
assert(not success and reason == sentinel and calls == 101)
local count,value = nested(2)
assert(count == 102 and value == 3)
print("register edges ok")

-- Compare reductions with single-step execution. Floating sums must round
-- after each addition, including on descending ranges and at large indices.
do
  local function both(seed,first,last,step)
    local left,right=seed,seed
    for i=first,last,step do left=left+i end
    for i=first,last,step do right=i+right end
    return string.pack("dd",left,right)
  end
  local function compare(...)
    local actual=both(...)
    debug.sethook(function() end,"",1)
    local reference=both(...)
    debug.sethook()
    assert(actual==reference)
  end
  compare(0x1p53,1,4097,1)
  compare(-0x1p53,4000,-1024,-3)
  compare(0.5,math.maxinteger-255,math.maxinteger,1)
  local t={}
  local expected=math.maxinteger
  for i=1,2048 do t[i]=i*7; expected=expected+t[i] end
  local function reverse()
    local sum=math.maxinteger
    for i=2048,1,-1 do sum=t[i]+sum end
    return sum
  end
  assert(reverse()==expected)
  local missed=0
  t[50]=nil
  setmetatable(t,{__index=function(_,i) missed=missed+1;return i*7 end})
  assert(reverse()==expected and missed==1)
end
