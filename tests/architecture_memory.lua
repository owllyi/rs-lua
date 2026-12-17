-- Measure live Lua-accounted bytes, not the process RSS.
local function measure(name,create)
  collectgarbage()
  local before=collectgarbage('count')
  local live={}
  for i=1,20000 do live[i]=create(i) end
  collectgarbage()
  local delta=collectgarbage('count')-before
  assert(#live==20000)
  print(name,math.floor(delta*1024+0.5))
end
local function suspend(x) coroutine.yield(x) end
measure('threads',function(i)
  local co=coroutine.create(suspend)
  local ok,x=coroutine.resume(co,i)
  assert(ok and x==i)
  return co
end)
measure('empty',function() return {} end)
measure('mixed',function(i) return {i,x=i+1} end)
