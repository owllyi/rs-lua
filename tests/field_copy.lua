-- Failed writes must resume at the store, with the original read committed.
local function copy(src,dst,k)
  dst.id = src.id
  dst[1] = src[k]
  return dst.id,dst[1]
end
local function exercise()
  local reads,writes = 0,0
  local src = setmetatable({}, {__index=function(_,k)
    reads = reads + 1
    return {k}
  end})
  local dst = setmetatable({}, {__newindex=function(t,k,v)
    writes = writes + 1
    coroutine.yield(k)
    rawset(t,k,v)
  end})
  local co = coroutine.create(copy)
  local ok,key = coroutine.resume(co,src,dst,"name")
  assert(ok and key == "id" and reads == 1)
  collectgarbage("collect")
  ok,key = coroutine.resume(co)
  assert(ok and key == 1 and reads == 2)
  collectgarbage("collect")
  local done,a,b = coroutine.resume(co)
  assert(done and reads == 2 and writes == 2)
  assert(a[1] == "id" and b[1] == "name")
  -- A plain read followed by a yielding __newindex must not be replayed.
  local plain = {id=17, name=23}
  local sink = setmetatable({},getmetatable(dst))
  co = coroutine.create(copy)
  ok,key = coroutine.resume(co,plain,sink,"name")
  assert(ok and key == "id")
  plain.id = 99
  ok,key = coroutine.resume(co)
  assert(ok and key == 1)
  plain.name = 99
  done,a,b = coroutine.resume(co)
  assert(done and a == 17 and b == 23 and writes == 4)
  for i=1,1000 do
    local row = {id=i, name=-i, false}
    local x,y = copy(row,row,"name")
    assert(x == i and y == -i)
  end
end
for _,mode in ipairs{"incremental","generational"} do
  collectgarbage(mode)
  exercise()
  debug.sethook(function() end,"",1)
  exercise()
  debug.sethook()
end
print("field copy OK")
