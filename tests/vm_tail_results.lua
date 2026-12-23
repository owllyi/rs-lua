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
