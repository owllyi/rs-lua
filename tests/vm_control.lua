-- Distinguish integer counters, rounded limits, and floating controls.
local lo,hi=math.mininteger,math.maxinteger
local function check(a,b,step,expected)
  local n=0
  for v=a,b,step do
    n=n+1
    assert(v==expected[n] and math.type(v)==math.type(expected[n]))
    if n==4 then break end
  end
  assert(n==#expected)
end
check(lo,hi,1,{lo,lo+1,lo+2,lo+3})
check(hi,lo,lo,{hi,-1})
check(hi-1,math.huge,1,{hi-1,hi})
check(lo+1,-math.huge,-1,{lo+1,lo})
check(lo,-math.huge,1,{})
check(hi,math.huge,-1,{})
check(1,3.9,1,{1,2,3})
check(-1,"-3.9",-1,{-1,-2,-3})
check("1",2,0.5,{1.0,1.5,2.0})
check(1,3,"1",{1.0,2.0,3.0})
local function failure(a,b,c,part)
  local ok,msg=pcall(check,a,b,c,{})
  assert(not ok and msg:find(part,1,true),msg)
end
failure(1,false,0,"'for' step is zero")
failure(false,false,false,"bad 'for' limit")
failure(false,1,false,"bad 'for' step")
failure(false,1,0.0,"bad 'for' initial value")
failure(1,1,-0.0,"'for' step is zero")
local x=9007199254740993
assert(x>0x1p53 and -x < -0x1p53 and hi < 0x1p63 and lo == -0x1p63)
local nan=0/0
for _,n in ipairs{lo,hi,0,0.0} do
  assert(not (n<nan or n<=nan or nan<n or nan<=n or n==nan))
end
assert("a\0b"<"a\0c" and "a"<"a\0" and not ("a\0" <= "a"))
-- Immediate comparisons recover both the original type and argument order.
for _,case in ipairs{
    {function(v) return v < 3 end,"__lt","integer",false},
    {function(v) return v <= 3.0 end,"__le","float",false},
    {function(v) return v > 3.0 end,"__lt","float",true},
    {function(v) return v >= 3 end,"__le","integer",true}} do
  local obj={}
  local function compare(a,b)
    if case[4] then a,b=b,a end
    assert(a==obj and b==3 and math.type(b)==case[3])
    coroutine.yield("pause")
    return true,false
  end
  setmetatable(obj,{[case[2]]=compare})
  local co=coroutine.create(case[1])
  local ok,value=coroutine.resume(co,obj)
  assert(ok and value=="pause",value)
  collectgarbage()
  ok,value=coroutine.resume(co)
  assert(ok and value==true and coroutine.status(co)=="dead",value)
end
-- false is a valid first result. A break must close the fourth value once.
local seen,closed=0,0
local closer=setmetatable({}, {__close=function(_,err)
  assert(err==nil)
  closed=closed+1
end})
local function iter(state,k)
  assert(state==closer)
  if k==nil then return false,9 end
  assert(k==false)
  return 2,12
end
for k,v in iter,closer,nil,closer do
  seen=seen+v
  if k then break end
end
assert(seen==21 and closed==1)
