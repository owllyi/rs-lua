local function check()
  local mt = debug.getmetatable("")
  local original = mt.__index
  local function call(s, first, last)
    return s:sub(first, last)
  end
  local s = "a\0bc"
  assert(call(s, 2, 3) == "\0b")
  local methods = {sub = function(self, x, y)
    assert(self == s and x == 2 and y == 3)
    return 17
  end}
  mt.__index = methods
  assert(call(s, 2, 3) == 17)
  methods.sub = function() return 23 end
  assert(call(s, 2, 3) == 23)
  methods.sub = nil
  local calls = 0
  setmetatable(methods, {__index = function(t, key)
    calls = calls + 1
    assert(t == methods and key == "sub")
    return original.sub
  end})
  assert(call(s, 2, 3) == "\0b" and calls == 1)
  mt.__index = function(self, key)
    calls = calls + 1
    assert(self == s and key == "sub")
    return original.sub
  end
  assert(call(s, 2, 3) == "\0b" and calls == 2)
  mt.__index = {}
  assert(not pcall(call, s, 2, 3))
  mt.__index = original
  assert(call(s, 2, 3) == "\0b")
  assert(call({sub = function() return 91 end}, 1, 2) == 91)
end
check()
local hits = 0
debug.sethook(function() hits=hits+1 end, "", 5)
check()
debug.sethook()
assert(hits > 0)

-- Calls at a loop or function entry must preserve all observable effects.
local function scan(text, start, step)
  for i=start,#text,step do
    if text:sub(i,i) == ':' then return i end
  end
  return #text+1
end
local function read(text, i)
  local a,b,c=text:byte(i,i+2)
  if a and a>=65 and a<=90 then return a,b,c end
  return nil
end
local function test()
 assert(scan('abc:def',1,1)==4)
 assert(scan('',1,1)==1)
 assert(scan('ab:de',1,2)==3)
 assert(scan('abcd',4,-1)==5)
 assert(scan('hello:',1.0,1.0)==6)
 assert(scan('hello:',1,'1')==6)
 assert(not pcall(scan,'hi',1,0))
 local a,b,c=read('AB',1)
 assert(a==65 and b==66 and c==nil)
 assert(read('test',1)==nil)
 local n=0
 local t=setmetatable({},{__len=function() return 3 end, __index=function(_,k)
  assert(k=='sub')
  n=n+1
  return function(_,x) return x==2 and ':' or '' end
 end})
 assert(scan(t,1,1)==2 and n==2)
end
test()
local observed={}
debug.sethook(function() observed[debug.getinfo(2,'f').func]=true end,'c')
test()
debug.sethook()
assert(observed[string.byte] and observed[string.sub])

-- Descending ranges, wraparound, hooks and yielding method lookup.
local function scan(text, start, finish, step, hit)
  for i=start,finish,step do
    if text:byte(i)==hit then return i end
  end
  return false
end
local tests={'', '\0','a\0b','abc','\255X'}
for _,text in ipairs(tests) do
  for _,step in ipairs{-3,-1,1,2,3,math.maxinteger,math.mininteger} do
    for _,start in ipairs{-5,-1,0,1,2,7} do
      for _,finish in ipairs{-5,-1,0,1,2,7} do
        for _,hit in ipairs{0,97,98,255} do
          local x=scan(text,start,finish,step,hit)
          debug.sethook(function() end,'c')
          local y=scan(text,start,finish,step,hit)
          debug.sethook()
          assert(x==y)
        end
      end
    end
  end
end
local t=setmetatable({}, {__index=function(self,key)
  return function(_,i) coroutine.yield(i); return i end
end})
local co=coroutine.create(function() return scan(t,1,5,1,3) end)
for _,expected in ipairs{1,2,3,3} do
 local ok,v=coroutine.resume(co)
 assert(ok and v==expected)
end
assert(coroutine.status(co)=='dead')

-- A suspended __index may be replaced while the lookup is in flight.
-- The pending method sees the original receiver and the next call sees
-- the new table. Neither lookup may replay the argument's side effect.
local function switching()
  local methods, lookup, effects = {}, 0, 0
  local mt = {__index=methods}
  local object = setmetatable({}, mt)
  local function argument()
    effects = effects+1
    return effects
  end
  setmetatable(methods, {__index=function(self, key)
    assert(self==methods and key=="step")
    lookup = lookup+1
    return coroutine.yield(key)
  end})
  local function run()
    local a = object:step(argument())
    return a, object:step(argument())
  end
  local co = coroutine.create(run)
  local ok, key = coroutine.resume(co)
  assert(ok and key=="step" and effects==0 and lookup==1)
  mt.__index = {step=function(self,n) assert(self==object) return n+20 end}
  collectgarbage()
  local done, a, b = coroutine.resume(co, function(self,n)
    assert(self==object)
    return n+10
  end)
  assert(done and a==11 and b==22 and lookup==1 and effects==2)
  assert(coroutine.status(co)=="dead")
  mt.__index.step = false
  assert(not pcall(run) and effects==3)
end
switching()

-- Numeric loops starting with a method call can enter the VM prefix.
-- Bound every long range so a wrapped counter cannot hang this test.
local function visit(obj, first, last, step)
  for i = first, last, step do
    if obj:record(i) then break end
  end
end

local function range(first, last, step, ...)
  local expected = {...}
  local n = 0
  local obj = {}
  function obj:record(i)
    n = n + 1
    assert(i == expected[n] and math.type(i) == "integer")
    return n == 4
  end
  visit(obj, first, last, step)
  assert(n == #expected)
end

local lo, hi = math.mininteger, math.maxinteger
range(hi, lo, 1)
range(lo, hi, -1)
range(hi, hi, 1, hi)
range(lo, lo, -1, lo)
range(lo, hi, 1, lo, lo+1, lo+2, lo+3)
range(hi, lo, -1, hi, hi-1, hi-2, hi-3)
range(hi, lo, lo, hi, -1)
range(lo, hi, hi, lo, -1, hi-1)
range(1, 5.5, 2, 1, 3, 5)
range(5, 0.5, -2, 5, 3, 1)
local ok, err = pcall(visit, {}, 1, 3, 0)
assert(not ok and err:find("step is zero", 1, true))
