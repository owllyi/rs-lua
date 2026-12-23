local function pack(...) return table.pack(...) end
local function none() return end
local function single(x) return x end
local function tail(f,...) return f(...) end
local function nested(n,f,...) if n==0 then return tail(f,...) end return nested(n-1,f,...) end
local function check()
  assert(pack(nested(25,none)).n==0)
  assert(pack(nested(25,single,nil)).n==1)
  local a,b,c = nested(25,single,42)
  assert(a==42 and b==nil and c==nil)
  local d,e,f = nested(25,table.unpack,{1,2,3})
  assert(d==1 and e==2 and f==3)
  local t=setmetatable({}, {__call=function(_,...) return ... end})
  local r=pack(nested(25,t,1,nil,3))
  assert(r.n==3 and r[1]==1 and r[2]==nil and r[3]==3)
end
check()
debug.sethook(function() end,'cr')
check()
debug.sethook()
local co=coroutine.create(function() return nested(25,coroutine.yield,11,nil,33) end)
local a,b,c,d=coroutine.resume(co)
assert(a and b==11 and c==nil and d==33)
local a,b,c=coroutine.resume(co,17,19)
assert(a and b==17 and c==19)

-- Return from a yielding tail chain into a suspended Lua caller twice.
-- Restarting either saved PC would repeat an observable side effect.
local steps = {}
local function pause(n)
  steps[#steps+1] = n
  local answer = coroutine.yield(n)
  steps[#steps+1] = answer
  return answer + n
end
local function caller()
  local first = nested(4, pause, 2)
  local second = nested(4, pause, first)
  return first + second
end
local worker = coroutine.create(caller)
debug.sethook(worker, function() end, 'cr', 1)
local ok, result = coroutine.resume(worker)
assert(ok and result == 2)
ok, result = coroutine.resume(worker, 5)
assert(ok and result == 7)
ok, result = coroutine.resume(worker, 11)
assert(ok and result == 25 and coroutine.status(worker) == 'dead')
assert(table.concat(steps, ',') == '2,5,7,11')

-- Resolve two __call receivers, then suspend inside the resolved Lua frame.
-- Neither the receiver list nor the original arguments may be expanded twice.
do
  local outer, inner, token = {}, {}, {}
  local count = 0
  setmetatable(outer, {__call = inner})
  setmetatable(inner, {__call = function(a, b, ...)
    count = count + 1
    assert(a == inner and b == outer)
    local args = table.pack(...)
    assert(args.n == 3 and args[1] == nil and args[2] == token and args[3] == false)
    assert(coroutine.yield(token) == outer)
    return table.unpack(args, 1, args.n)
  end})
  local function tail(...) return outer(...) end
  for i = 1, 2 do
    local co = coroutine.create(function()
      if i == 1 then return tail(nil, token, false) end
      local x, y, z = outer(nil, token, false)
      return x, y, z
    end)
    local ok, value = coroutine.resume(co)
    assert(ok and value == token)
    collectgarbage("collect")
    local result = table.pack(coroutine.resume(co, outer))
    assert(result.n == 4 and result[1] and result[2] == nil)
    assert(result[3] == token and result[4] == false and count == i)
    assert(coroutine.status(co) == "dead")
  end
  setmetatable(inner, {__call = select})
  assert(not pcall(outer, 1))
  setmetatable(inner, {__call = rawequal})
  assert(outer() == false)
end
