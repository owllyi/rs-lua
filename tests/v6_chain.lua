-- Same loop and caller for lookup, delegation, Lua/host targets and suspension.
local n, route, target = tonumber(arg[1]), arg[2], arg[3]
local function identity(x) return x end
local function pause(x) coroutine.yield(x) return x end
local f = assert(({lua=identity, host=math.abs, pause=pause})[target])
local index_calls = 0
local methods = {read=f}
local objects = {
  hit=methods,
  delegate=setmetatable({}, {__index=methods}),
  method=setmetatable({}, {__index=function(_, k)
    index_calls=index_calls+1
    return methods[k]
  end}),
}
local object = assert(objects[route])
local function run()
  local sum = 0
  for i=1,n do
    local value = object.read(i)
    sum = sum + value
  end
  return sum
end
local result
if target=="pause" then
  local co=coroutine.create(run)
  for i=1,n do
    local ok,x=coroutine.resume(co)
    assert(ok and x==i)
  end
  local ok
  ok,result=coroutine.resume(co)
  assert(ok and coroutine.status(co)=="dead")
else
  result=run()
end
assert(result==n*(n+1)//2)
assert(index_calls==(route=="method" and n or 0))
print(result,index_calls)
