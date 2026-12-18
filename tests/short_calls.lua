local char, sub = string.char, string.sub
local blob = ("a\0\255"):rep(25)
local function exercise()
  local text="zz\0\255aabb!"
  local x,y=text:find("[\0\255]",-7)
  assert(x==3 and y==3)
  x,y=text:find("[a-b]",4)
  assert(x==5 and y==5)
  x,y=text:find("[a-b]+",4)
  assert(x==5 and y==8)
  assert(text:find("[b-a]")==nil and text:find("[^z]")==3)
  assert(text:find("[%%]")==nil and text:find("!",1,true)==9)
  for i=1,500 do
    local a,b = char(97,0,255)
    local left,right = blob:match("^(a%z)(.)")
    assert(left=="a\0" and right=="\255")
    left,right = blob:match("^()(%a)")
    assert(left==1 and right=="a")
    left,right = blob:match("^%a%z.")
    assert(left==a and right==nil)
    left,right = blob:match("^(.)(.)(.)")
    assert(left=="a" and right=="\0")
    left,right = blob:match("^(.*)()")
    assert(left==blob and right==#blob+1)
    assert(a=="a\0\255" and b==nil)
    assert(sub(blob,-3,nil)==a and sub(blob,math.mininteger,3)==a)
    assert(sub(blob,4,1)==char() and sub(blob,1,75)==blob)
    assert(sub(123,"2")=="23" and char(65.0,"66")=="AB")
    local x,y=sub(blob,2,3)
    assert(x=="\0\255" and y==nil)
    if i%17==0 then collectgarbage("step",1) end
  end
  assert(not pcall(function() local x=char(256) end))
  assert(not pcall(function() local x=sub(blob,nil) end))
  local args={}
  for i=1,17 do args[i]=65 end
  assert(char(table.unpack(args))==("A"):rep(17))
  string.sub=function() return "changed" end
  assert(blob:sub(1,1)=="changed")
  string.sub=sub
end
for _,mode in ipairs{"incremental","generational"} do
  collectgarbage(mode)
  exercise()
  local seen={}
  debug.sethook(function() seen[debug.getinfo(2,"f").func]=true end,"c")
  exercise()
  debug.sethook()
  assert(seen[char] and seen[sub])
  print(mode,"ok")
end

-- A range may consume the escape from a pair of percent signs.
do
  local text = "a]%"
  local a,b=text:find("[a-%%]")
  assert(a==2 and b==2 and text:match("[a-%%]()")==3)
  assert(text:match("[^a-%%]+")=="a")
  assert((text:gsub("[a-%%]", "!"))=="a!%")
end

-- A miss at init may still produce captures later in the subject.
do
  local function pair(s, p, i)
    local a, b = string.match(s, p, i)
    return a, b
  end
  for _, text in ipairs{"key:42", "...key:42", "key:42", "key:42\0"} do
    local a,b = pair(text, "(%a+):(%d+)", 1)
    assert(a=="key" and b=="42")
  end
  local a,b = pair("xxkey:42", "()(%a+)", -6)
  assert(a==3 and b=="key")
  assert(pair("...key", "^(%a+)")==nil)
  assert(pair("...", "(%a+)")==nil)
  assert(pair("x", "(%d+)(")==nil)
  assert(not pcall(pair, "x2", "(%d+)("))
  assert(pair("aab", "(a)(a)(b)")=="a")
  assert(pair("abc", "()$", 1)==4)
end

-- Greedy character classes must give bytes back to the next atom.
do
  local word = string.rep("abc", 50)
  local a,b = string.match(word.."123", "(%a+)c(%d+)")
  assert(a==word:sub(1,-2) and b=="123")
  assert(string.match("ab\0\0!", "(%D*)!")=="ab\0\0")
  assert(string.match("%%%!", "(%%+)!")=="%%%")
end

-- Compare repeated byte classes with single-byte membership in the active
-- locale, including high bytes, embedded zeroes and negated classes.
do
  for spec in ("adwsADWS"):gmatch(".") do
    local atom = "%"..spec
    for n=0,255 do
      local c=string.char(n)
      local member=c:match("^"..atom.."$")~=nil
      local text=c:rep(80)
      assert((text:match("^"..atom.."+$")~=nil)==member)
      local a,b=text:match("^("..atom.."*)()")
      assert(a==(member and text or "") and b==#a+1)
    end
  end
end

-- Excess arguments must be evaluated, then discarded by fixed leaves.
local function extra_args()
  local seen,total=0,0
  local function extra() seen=seen+1 return {},17 end
  local function first(x) return x end
  local function add(a,b) return a+b end
  local function acc(x) total=total+x return total end
  local function constant() return 7 end
  local x=first(3,extra(),nil)
  local y=add(2,3,extra())
  local z=acc(4,extra(),false)
  local k=constant(extra(),42)
  assert(x==3 and y==5 and z==4 and total==4 and k==7 and seen==4)
  assert(first()==nil and not pcall(add,1))
  local obj=setmetatable({}, {__add=function() return 99 end})
  local v=add(obj,2,nil)
  assert(v==99)
end
extra_args()
debug.sethook(function() end,"cr")
extra_args()
debug.sethook()

-- Cache hits must preserve binary bytes, including zero.
do
  local bytes={}
  for i=0,255 do bytes[i+1]=string.char(i) end
  local text=table.concat(bytes)
  for i=1,256 do
    local b=string.sub(text,i,i)
    assert(b==bytes[i])
  end
end

-- A prefix miss can suspend. The resumed instruction must not replay writes.
local function project(src, dst, key)
  dst.id=src.id
  dst[1]=src[key]
  dst.hidden=not src.visible
  return dst.id,dst[1],dst.hidden
end
local function check_project()
  local writes=0
  local dst=setmetatable({}, {__newindex=function(t,k,v)
    writes=writes+1
    rawset(t,k,v)
  end})
  local src=setmetatable({id=7}, {__index=function(_,key)
    return coroutine.yield(key)
  end})
  local co=coroutine.create(function() return project(src,dst,1) end)
  local ok,key=coroutine.resume(co)
  assert(ok and key==1 and writes==1)
  ok,key=coroutine.resume(co,42)
  assert(ok and key=="visible" and writes==2)
  local done,id,value,hidden=coroutine.resume(co,0)
  assert(done and id==7 and value==42 and hidden==false and writes==3)
  for _,visible in ipairs{false,0,"",true} do
    local a,b,c=project({id=8,9,visible=visible},dst,1)
    assert(a==8 and b==9 and c==(not visible) and writes==3)
  end
end
check_project()
debug.sethook(function() end,"",1)
check_project()
debug.sethook()

-- A cached accessor must observe mutations, including replacement of __index.
local function accessors()
  local function field(t) return t.id end
  local function first(t) return t[1] end
  local function get(t,k) return t[k] end
  local function invert(x) return not x end
  local t={id=1,2}
  assert(field(t)==1 and first(t)==2 and get(t,1.0)==2)
  t.id=false
  t[1]=nil
  assert(field(t)==false and first(t)==nil and get(t,"id")==false)
  local mt={__index={id=4,5}}
  setmetatable(t,mt)
  t.id=nil
  assert(field(t)==4 and first(t)==5)
  mt.__index=function(_,key) return coroutine.yield(key) end
  local co=coroutine.create(function()
    local x=field(t)
    local y=first(t)
    local z=get(t,"other")
    return x+y+z
  end)
  for i,key in ipairs{"id",1,"other",6} do
    local ok,value=coroutine.resume(co,i-1)
    assert(ok and value==key)
  end
  assert(invert(false) and invert(nil) and not invert(0))
  assert(not pcall(field,nil))
  local copy=assert(load(string.dump(field,true)))
  assert(copy({id=42})==42)
end
accessors()
debug.sethook(function() end,"cr")
accessors()
debug.sethook()

-- Fixed and open result lists must agree across prefix and full returns.
local function check_returns()
  local closed=0
  local mt={__close=function() closed=closed+1 end}
  local function full(a,b,c,d)
    local guard <close> = setmetatable({},mt)
    return d,c,b,a
  end
  local function quick(a,b,c,d) return d,c,b,a end
  local function none() end
  for _,f in ipairs{quick,full} do
    local a,b,c,d=1,false,nil,4
    f(a,b,c,d)
    local one=f(a,b,c,d)
    assert(one==4)
    local x,y,z,w,pad=f(a,b,c,d)
    assert(x==4 and y==nil and z==false and w==1 and pad==nil)
    local r=table.pack(f(a,b,c,d))
    assert(r.n==4 and r[1]==4 and r[2]==nil and r[3]==false and r[4]==1)
    a,b,c,d=f(a,b,c,d)
    assert(a==4 and b==nil and c==false and d==1)
    local missing=none()
    assert(missing==nil)
  end
  assert(closed==5)
end
check_returns()
debug.sethook(function() end,"",1)
check_returns()
debug.sethook()

-- Immediate equality never coerces strings or calls a table's __eq.
local function branch(v)
  if not v then return 1 end
  if v=="null" then return 2 end
  if v==0 then return 3 end
  if v==-127 then return 4 end
  if v==128 then return 5 end
  return 6
end
local function check_branches()
  local obj=setmetatable({}, {__eq=function() error("unexpected comparison") end})
  local values={false,"null",0,-127,128,0.0,-0.0,-127.0,128.0,"0",obj,0/0,true}
  local expected={1,2,3,4,5,3,3,4,5,6,6,6,6}
  assert(branch(nil)==1)
  for i,v in ipairs(values) do
    local result=branch(v)
    assert(result==expected[i])
    assert((v==0)==(result==3) and (v=="null")== (result==2))
  end
  local n=0
  repeat n=n+1 until n==8
  assert(n==8)
end
check_branches()
debug.sethook(function() end,"",1)
check_branches()
debug.sethook()

-- Check overlapping result moves, nil padding and close links after resume.
do
  local closed=0
  local mt={__close=function() closed=closed+1 end}
  local function relay(...)
    local guard <close> = setmetatable({},mt)
    return ...
  end
  local function worker(...)
    local guard <close> = setmetatable({},mt)
    local values=table.pack(coroutine.yield(relay(...)))
    local a,b,c,d,e=relay(table.unpack(values,1,3))
    assert(a==1 and b==nil and c==3 and d==nil and e==nil)
    return relay(table.unpack(values,1,values.n))
  end
  for _,n in ipairs{3,8,33,129,513} do
    local args={}
    for i=1,n do if i%2==1 then args[i]=i end end
    local co=coroutine.create(worker)
    for pass=1,2 do
      local result=table.pack(coroutine.resume(co,table.unpack(args,1,n)))
      assert(result[1] and result.n==n+1)
      for i=1,n do assert(result[i+1]==args[i]) end
      assert(coroutine.status(co)==(pass==1 and "suspended" or "dead"))
    end
    assert(closed==4)
    closed=0
  end
end

-- Entry padding is reusable only on the first visit to a fixed frame.
do
  local function fresh(x)
    local a,b,c,d
    return x,a,b,c,d
  end
  local function revisit(n)
    ::again::
    local x,y
    assert(x==nil and y==nil)
    x,y=n,{}
    n=n-1
    if n>0 then goto again end
  end
  local function check(f)
    local values=table.pack(f(42,1,2,3,4))
    assert(values.n==5 and values[1]==42)
    for i=2,5 do assert(values[i]==nil) end
    assert(f()==nil)
    revisit(12)
  end
  check(fresh)
  check(assert(load(string.dump(fresh,true))))
  debug.sethook(function() end,"",1)
  check(fresh)
  debug.sethook()
end

-- The caller may discard, pad or forward a single result. Side effects
-- and errors must still happen exactly once when the result is unused.
local function result_modes()
  local total=0
  local function add(x) total=total+x return total end
  local function identity(x) return x end
  local function field(t) return t.key end
  add(2)
  assert(total==2)
  local a,b,c=add(3)
  assert(total==5 and a==5 and b==nil and c==nil)
  local t=table.pack("prefix",add(4))
  assert(t.n==2 and t[2]==9 and total==9)
  local r=table.pack(identity(nil))
  assert(r.n==1 and r[1]==nil)
  local list={1,identity(false)}
  assert(#list==2 and list[2]==false)
  local hits=0
  local obj=setmetatable({}, {__index=function()
    hits=hits+1
    return 42
  end})
  field(obj)
  assert(hits==1)
  assert(not pcall(function() field(false) end))
  local function iterator(_,k) return k+1 end
  local sum=0
  for k,v in iterator,false,0 do
    assert(v==nil)
    sum=sum+k
    if k==4 then break end
  end
  assert(sum==10)
end
result_modes()
debug.sethook(function() end,"cr")
result_modes()
debug.sethook()
