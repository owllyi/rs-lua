-- Time execution only. Each case runs in a fresh interpreter.
local name = arg[1]
local cases = {
  gc = function()
    local ring, sum = {}, 0
    for i=1,200000 do
      local v = {i,i+1}
      ring[(i%256)+1] = v
      sum = sum+v[2]
    end
    collectgarbage("collect")
    return sum+ring[1][1]
  end,
  coroutine = function()
    local co = coroutine.create(function()
      for i=1,100000 do coroutine.yield(i) end
    end)
    local sum = 0
    for i=1,100000 do
      local ok,v = coroutine.resume(co)
      assert(ok and v==i)
      sum = sum+v
    end
    assert(coroutine.resume(co) and coroutine.status(co)=="dead")
    return sum
  end,
}
local run
if name=="gc_inc" or name=="gc_gen" then
  collectgarbage(name=="gc_inc" and "incremental" or "generational")
  run = cases.gc
elseif name=="coroutine" then
  run = cases.coroutine
else
  run = assert(loadfile("tests/lua/"..name..".lua"))
end
collectgarbage("collect")
local start = os.clock()
local result = run()
local elapsed = os.clock()-start
print(result, string.format("%.6f",elapsed))
