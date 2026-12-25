local text = ("abcd"):rep(16)
local byte,sub=string.byte,string.sub
local letters={a=97,b=98,c=99,d=100}
local function scan(n)
  local s=0
  for i=1,n do s=s+text:byte((i&3)+1) end
  return s
end
local function bound(n)
  local s=0
  for i=1,n do s=s+byte(text,(i&3)+1) end
  return s
end
local function slice(n)
  local s=0
  for i=1,n do local j=(i&3)+1; s=s+letters[text:sub(j,j)] end
  return s
end
local function local_slice(n)
  local s=0
  for i=1,n do local j=(i&3)+1; s=s+letters[sub(text,j,j)] end
  return s
end
local function noop(self,i) return i end
local function lookup(n)
  local s=0
  for i=1,n do s=s+text:probe((i&3)+1) end
  return s
end
local function direct(n)
  local s=0
  for i=1,n do s=s+noop(text,(i&3)+1) end
  return s
end
assert(string.probe==nil)
string.probe=noop
local cases={byte={scan,bound},sub={slice,local_slice},lua={lookup,direct}}
local function measure(f,n,expect)
  local t=os.clock()
  local v=f(n)
  t=os.clock()-t
  assert(v==expect and t>0)
  return t
end
for i=1,#arg do
  local key,order=arg[i]:match("^(%a+)(%d)$")
  local a,b=table.unpack(cases[key])
  local n=50000
  local expect=(key=="lua" and 10 or 394)*n//4
  a(400); b(400)
  collectgarbage()
  if order=="1" then a,b=b,a end
  local x=measure(a,n,expect)
  local y=measure(b,n,expect)
  local z=measure(b,n,expect)
  local w=measure(a,n,expect)
  print(key,order,x,y,z,w)
end
string.probe=nil
