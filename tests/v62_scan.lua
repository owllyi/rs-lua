-- Identical input, output and loop length across related cases.
local text = ("abcd"):rep(16)
local byte, sub = string.byte, string.sub
local codes = {97,98,99,100}
local chars = {"a","b","c","d"}
local function lookup(_,j) return codes[j] end
local hit = {read=lookup}
local proxy = setmetatable({}, {__index=hit})
local function read(t,n)
  local sum = 0
  for i=1,n do sum=sum+t:read((i&3)+1) end
  return sum
end
local cases = {
  plain=function(n)
    local sum=0
    for i=1,n do sum=sum+codes[(i&3)+1] end
    return sum
  end,
  bound=function(n)
    local sum=0
    for i=1,n do sum=sum+lookup(hit,(i&3)+1) end
    return sum
  end,
  hit=function(n) return read(hit,n) end,
  proxy=function(n) return read(proxy,n) end,
  byte=function(n)
    local sum=0
    for i=1,n do sum=sum+byte(text,(i&3)+1) end
    return sum
  end,
  method=function(n)
    local sum=0
    for i=1,n do sum=sum+text:byte((i&3)+1) end
    return sum
  end,
  explicit=function(n)
    local sum=0
    for i=1,n do local j=(i&3)+1; sum=sum+byte(text,j,j) end
    return sum
  end,
  substring=function(n)
    local sum=0
    for i=1,n do local j=(i&3)+1; if sub(text,j,j)==chars[j] then sum=sum+1 end end
    return sum
  end,
  submethod=function(n)
    local sum=0
    for i=1,n do local j=(i&3)+1; if text:sub(j,j)==chars[j] then sum=sum+1 end end
    return sum
  end,
  reuse=function(n)
    local sum,t=0,{}
    for i=1,n do t[1]=i; t[2]=i+1; sum=sum+t[2] end
    return sum
  end,
  fresh=function(n)
    local sum=0
    for i=1,n do local t={}; t[1]=i; t[2]=i+1; sum=sum+t[2] end
    return sum
  end
}
for i=2,#arg do
  local name,n=arg[i],tonumber(arg[1])
  local f=assert(cases[name])
  f(400)
  collectgarbage()
  local start=os.clock()
  local v=f(n)
  local dt=os.clock()-start
  local expected=n*394//4
  if name=="substring" or name=="submethod" then expected=n end
  if name=="fresh" or name=="reuse" then expected=n*(n+3)//2 end
  assert(v==expected)
  print(name,v,dt)
end
