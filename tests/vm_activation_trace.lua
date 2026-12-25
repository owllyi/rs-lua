-- Run from a C host. Only the final integer leaves the coroutine.
local function zero() end
local function one(x) return x end
local function triple(x) return x,nil,x+1 end
local function hidden(first,...v)
  local k=2
  assert(v[k]==first and v[1]==nil)
  return ...
end
local function named(first,...v)
  v[1]=first
  assert(v.n==3)
  return ...
end
local function pass(f,...) return f(...) end
local function send(...) return coroutine.yield(...) end
local function finish(x)
  local cap=function() return x end
  return one(cap())
end
local closed=""
local function drop(self,err)
  coroutine.yield()
  closed=closed..self[1]
  if self[1]=="b" then error("replaced",0) end
  if self[1]=="a" then assert(err=="replaced") else assert(err==nil) end
end
local function guard(id) return setmetatable({id},{__close=drop}) end
local function open(x,...)
  local o <close> = guard("r")
  return x,...
end
local function broken()
  local a <close> = guard("a")
  local b <close> = guard("b")
end
local a,b=zero()
assert(a==nil and b==nil)
one(77)
a,b=one(9)
assert(a==9 and b==nil)
a,b=triple(10)
assert(a==10 and b==nil)
local x,y,z=pass(hidden,7,nil,7,8)
assert(x==nil and y==7 and z==8)
x,y,z=pass(named,8,nil,9,10)
assert(x==8 and y==9 and z==10)
assert(select("#",pass(send))==0)
local f=finish(12)
do
  local block <close> = guard("s")
end
local res=table.pack(pass(open,11,nil,13,14))
assert(res.n==4 and res[1]==11 and res[2]==nil and res[3]==13 and res[4]==14)
local ok,msg=pcall(broken)
assert(not ok and msg=="replaced" and closed=="srba")
-- A synchronous exception must unwind the Lua frame before the next close.
local function sync(self,err)
  if self[1]=="y" then error("inner",0) end
  assert(err=="inner")
  closed=closed..self[1]
end
local function fails()
  local a <close> = setmetatable({"x"},{__close=sync})
  local b <close> = setmetatable({"y"},{__close=sync})
end
ok,msg=pcall(fails)
assert(not ok and msg=="inner" and closed=="srbax")
return f+x+y+z+res.n
