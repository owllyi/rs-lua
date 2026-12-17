-- Record Lua allocator bytes retained before a collection, not process RSS.
local function recursion(x,y,z)
  return 1+recursion(x,y,z)
end
local function used() return collectgarbage("count") end
collectgarbage()
local start=used()
local ok,err=xpcall(recursion,recursion)
assert(not ok and err=="error in error handling")
local overflow=used()-start
print("overflow KiB",overflow)
assert(pcall(function() return 42 end))
collectgarbage()
local recovered=used()-start
print("overflow after GC KiB",recovered)
local function deep(n)
  if n==0 then return coroutine.yield("paused") end
  return 1+deep(n-1)
end
local co=coroutine.create(function() return deep(50000) end)
collectgarbage()
start=used()
local success,msg=coroutine.resume(co)
assert(success and msg=="paused")
print("suspended KiB",used()-start)
assert(coroutine.close(co))
local closed=used()-start
print("closed KiB",closed)
collectgarbage()
assert(coroutine.status(co)=="dead")
print("after GC KiB",used()-start)
if arg[1]=="check-retention" then
  assert(recovered<256 and closed<256, "unused stack capacity retained")
end
