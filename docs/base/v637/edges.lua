local function run(it)
  local n=0
  for k,v in it,{},0 do
    assert(k==v)
    n=n+k
  end
  return n
end
local function iter(_,i)
  if i==8 then return end
  return i+1,i+1
end
assert(run(iter)==36)
assert(run(setmetatable({},{__call=function(_,...) return iter(...) end}))==36)
local co=coroutine.create(function()
  return run(function(t,i)
    coroutine.yield(i)
    return iter(t,i)
  end)
end)
for i=0,8 do
  local ok,k=coroutine.resume(co)
  assert(ok and k==i)
end
local ok,v=coroutine.resume(co)
assert(ok and v==36)
local function recurse()
  for _ in recurse do end
end
local ok,msg=pcall(recurse)
assert(not ok and msg:find('stack overflow',1,true))
assert(run(iter)==36)
print('ok')
