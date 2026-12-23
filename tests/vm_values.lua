-- Exercise the load, move, nil range and boolean skip instructions.
-- Also cover an inherited cell and a recursive closure capturing itself.
local src = [[
local function make(x)
  local i,f,k = -65535,65536.0,"constant"
  local a,b,c
  local yes,no = true,false
  local function rec(n)
    if n > 0 then return rec(n-1) end
    local prev = x
    x = k
    return prev,x,i,f,a,b,c,yes,no,i<f
  end
  local function setter() return function(v) x=v end end
  return rec, setter()
end
return make
]]
for _,strip in ipairs{false,true} do
  local make = assert(load(string.dump(assert(load(src, "=values")),strip)))()
  local obj = {}
  local rec,set = make(obj)
  assert(debug.upvalueid(rec,2) == debug.upvalueid(set,1))
  local a,b,c,d,e,f,g,h,i,j = rec(3)
  assert(a==obj and b=="constant" and c==-65535 and d==65536)
  assert(math.type(c)=="integer" and math.type(d)=="float")
  assert(e==nil and f==nil and g==nil and h==true and i==false and j==true)
  set(false)
  collectgarbage("collect")
  assert(rec(2)==false)
end
local env = {}
local declare = assert(load("global value = false", "=declare", "t", env))
declare()
local ok,msg = pcall(declare)
assert(not ok and msg == "declare:1: global 'value' already defined", msg)
assert(env.value == false)
