-- Exercise a shared call site with cache hits, ordinary calls and suspension.
local function worker()
  local lib = {apply=string.upper}
  local count = 0
  for i=1,120 do
    local j = i%6
    if j==1 then lib.apply=string.upper
    elseif j==2 then lib.apply=string.reverse
    elseif j==3 then lib.apply=type
    elseif j==4 then lib.apply=coroutine.yield
    elseif j==5 then lib.apply=string.lower
    else lib.apply=string.len end
    local result = lib.apply("Lua")
    local expected = ({"LUA","auL","string",i,"lua"})[j] or 3
    assert(result == expected)
    count = count+1
  end
  return count
end
for _,hooked in ipairs{false,true} do
  local co = coroutine.create(worker)
  if hooked then debug.sethook(co,function() end,"",1) end
  local ok,v = coroutine.resume(co)
  for i=4,120,6 do
    assert(ok and v=="Lua" and coroutine.status(co)=="suspended")
    collectgarbage("collect")
    ok,v = coroutine.resume(co,i)
  end
  assert(ok and v==120 and coroutine.status(co)=="dead")
end

-- A suspended loop must reload the callee after its parent mutates the table.
local callbacks = {step=coroutine.yield}
local co = coroutine.create(function()
  local sum = 0
  for i=1,10 do sum = sum + callbacks.step(i) end
  return sum
end)
local ok,v = coroutine.resume(co)
assert(ok and v==1)
callbacks.step = math.abs
ok,v = coroutine.resume(co,100)
assert(ok and v==154 and coroutine.status(co)=="dead")
print("call switch OK")
