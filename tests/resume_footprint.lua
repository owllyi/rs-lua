-- Keep many shallow suspended threads live at once.
local threads = {}
local function run(x)
  coroutine.yield(x)
  return x + 1
end
collectgarbage("collect")
local base = collectgarbage("count")
for i=1,10000 do
  local co = coroutine.create(run)
  threads[i] = co
  local ok, v = coroutine.resume(co, i)
  assert(ok and v == i)
end
collectgarbage("collect")
print("live KiB", collectgarbage("count") - base)
for i, co in ipairs(threads) do
  local ok, v = coroutine.resume(co)
  assert(ok and v == i + 1)
end
