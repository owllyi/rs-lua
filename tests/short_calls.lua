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
