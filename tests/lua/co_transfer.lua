local resume, yield = coroutine.resume, coroutine.yield
local co = coroutine.create(function(x)
  for i=1,100000 do x = yield(x+1) end
  return x
end)
local x = 0
for i=1,100001 do
  local ok, y = resume(co,x)
  assert(ok and y == math.min(i,100000))
  x = y
end
assert(coroutine.status(co) == "dead")
return x
