local function f(x,y)
  if x then return not y end
  return false
end
local count=0
local function check()
  for _,x in ipairs{0,false,true,'',{}} do
    for _,y in ipairs{0,false,true,'',{}} do
      assert(f(x,y)==(x and not y or false))
    end
  end
  assert(f(true,nil) and not f(nil,true))
end
check()
debug.sethook(function() count=count+1 end,'',1)
check()
debug.sethook()
print('count',count)
local function recurse(n)
  if n==0 then coroutine.yield(41) return 0 end
  return 1+recurse(n-1)
end
local co=coroutine.create(function() return pcall(recurse,1200) end)
local ok,x=coroutine.resume(co)
assert(ok and x==41)
collectgarbage()
local done,success,v=coroutine.resume(co)
assert(done and success and v==1200)
local t={}
for i=1,4096 do t[i*5]=i t['k'..i]=i end
for i=1,4096,2 do t['k'..i]=nil end
for i=1,20480 do t[i]=i end
collectgarbage()
for i=1,4096 do
  assert(t[i*5]==i*5 and t['k'..i]==(i%2==0 and i or nil))
end
print('array',#t)
