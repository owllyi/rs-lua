-- 5.5.1 arithmetic pairs. Check primitive dispatch, operand order and
-- exactly one resumable fallback. Constants outside sC force K operands.
local cases = {
  {"x+3","add",4,3}, {"3+x","add",4,3,true},
  {"x-3","sub",-2,3}, {"x+257","add",258,257}, {"257+x","add",258,257,true},
  {"x-257","sub",-256,257}, {"x*3","mul",3,3}, {"x%3","mod",1,3},
  {"x^3","pow",1.0,3}, {"x/3","div",1/3,3}, {"x//3","idiv",0,3},
  {"x&3","band",1,3}, {"x|3","bor",3,3}, {"x~3","bxor",2,3},
  {"3<<x","shl",6,3,true}, {"x>>3","shr",0,3}, {"x<<3","shl",8,3},
  {"x+y","add",4}, {"x-y","sub",-2}, {"x*y","mul",3},
  {"x%y","mod",1}, {"x^y","pow",1.0}, {"x/y","div",1/3}, {"x//y","idiv",0},
  {"x&y","band",1}, {"x|y","bor",3}, {"x~y","bxor",2},
  {"x<<y","shl",8}, {"x>>y","shr",0}, {"-x","unm",-1}, {"~x","bnot",-2},
  {"#x","len",3}, {"x..y","concat","13"},
}
for _,c in ipairs(cases) do
  local f = assert(load("local x,y=...; return "..c[1], "=arith"))
  for _,run in ipairs{f,assert(load(string.dump(f,true)))} do
    local fetches = 0
    local function traced()
      local co = coroutine.create(run)
      debug.sethook(co,function()
        if debug.getinfo(2,"f").func==run then fetches=fetches+1 end
      end,"",1)
      return co
    end
    local done,v = coroutine.resume(traced(),c[2]=="len" and "abc" or 1,3)
    assert(done and fetches>0)
    local ordinary = fetches
    fetches = 0
    assert(v==c[3] and math.type(v)==math.type(c[3]),c[1])
    local mt,token = {},{}
    local obj = setmetatable({},mt)
    local calls = 0
    mt["__"..c[2]] = function(a,b)
      calls=calls+1
      local other = c[4] or (c[1]:find("y") and 3 or obj)
      if c[5] then a,b=b,a end
      assert(a==obj and b==other, c[1])
      return coroutine.yield(c[2])
    end
    local co = traced()
    local ok,what = coroutine.resume(co,obj,3)
    assert(ok and what==c[2], tostring(what).." in "..c[1])
    collectgarbage("collect")
    local done,value,extra = coroutine.resume(co,token,42)
    assert(done and value==token and extra==nil and calls==1 and coroutine.status(co)=="dead",c[1])
    local paired = c[2]~="len" and c[2]~="unm" and c[2]~="bnot" and c[2]~="concat"
    assert(fetches==ordinary+(paired and 1 or 0),c[1])
  end
end

local function edges(a,b) return a//b,a%b,a<<b,a>>b,not a end
local min,max = math.mininteger,math.maxinteger
local q,r,l,h,n = edges(min,-1)
assert(q==min and r==0 and l==1<<62 and h==0 and n==false)
q,r,l,h = edges(13,min)
assert(q==-1 and r==min+13 and l==0 and h==0)
q,r,l,h = edges(-13,4)
assert(q==-4 and r==3 and l==-208 and h==max>>3)
q,r = edges(13.0,-4)
assert(q==-4 and r==-3 and math.type(q)=="float" and math.type(r)=="float")
local function mod(a,b) return a%b end
assert(1/mod(-4.0,2)==-math.huge)
assert(1/mod(4.0,-2)==math.huge)
assert(mod(3.5,-2.0)==-0.5)
local function check(expr,reason)
  local ok,e = pcall(assert(load("local x,y=...\nreturn "..expr,"=arith")),1,0)
  assert(not ok and e=="arith:2: "..reason,e)
end
check("x//y","attempt to divide by zero")
check("x//0","attempt to divide by zero")
check("x%y","attempt to perform 'n%0'")
check("x%0","attempt to perform 'n%0'")

-- A yielded concat continues reducing the untouched prefix, right to left.
local mt = {__concat=function(a,b) return coroutine.yield(a,b) end}
local x = setmetatable({},mt)
local co = coroutine.create(function() return "p"..x..x..4 end)
local ok,a,b = coroutine.resume(co)
assert(ok and a==x and b==4)
ok,a,b = coroutine.resume(co,"first")
assert(ok and a==x and b=="first")
ok,a,b = coroutine.resume(co,"second")
assert(ok and a=="psecond" and b==nil and coroutine.status(co)=="dead")
