-- Resume without moving any Lua arguments or yield results.
local yield, resume = coroutine.yield, coroutine.resume
local co = coroutine.create(function()
  for i=1,200000 do yield() end
  return 42
end)
for i=1,200000 do
  local ok,v = resume(co)
  assert(ok and v == nil)
end
local ok,result = resume(co)
assert(ok and result == 42 and coroutine.status(co) == "dead")
return result
