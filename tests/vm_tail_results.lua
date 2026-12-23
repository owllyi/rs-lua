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
