-- Run each case in its own process, e.g. lua gc_short_tables.lua incremental record
local mode, shape = ...
assert(mode == "incremental" or mode == "generational")
local roots = {}
local count, window = 400000, 512
collectgarbage(mode)
collectgarbage("collect")
local baseline = collectgarbage("count")
local start = os.clock()
if shape == "empty" then
  for i = 1, count do roots[i % window] = {} end
elseif shape == "array" then
  for i = 1, count do roots[i % window] = {i, i + 1} end
elseif shape == "record" then
  for i = 1, count do roots[i % window] = {x = i, y = i + 1} end
else
  error("expected empty, array or record")
end
collectgarbage("collect")
local elapsed = os.clock() - start
local retained = collectgarbage("count") - baseline
for i = count - window + 1, count do
  local v = roots[i % window]
  if shape == "empty" then
    assert(next(v) == nil)
  elseif shape == "array" then
    assert(v[1] == i and v[2] == i + 1)
  else
    assert(v.x == i and v.y == i + 1)
  end
end
print(string.format("%.6f %.3f", elapsed, retained))
