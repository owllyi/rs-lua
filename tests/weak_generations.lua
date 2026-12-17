-- An old ephemeron table must retain a chain while its first key is
-- reachable, including during resurrection, then drop the entire cycle.
local keys = setmetatable({}, {__mode='k'})
local weak = setmetatable({}, {__mode='v'})
local saved, finalized = nil, 0
local mt = {__gc=function(key)
  finalized = finalized + 1
  assert(weak[1] == nil)
  saved = key
end}
local function check(root)
  local k = root
  for j=1,32 do
    k = keys[k]
    assert(k and k.index == j)
  end
  assert(keys[k] == root)
end
local function populate()
  local root = setmetatable({},mt)
  local tail = root
  for j=1,32 do
    local child = {index=j}
    keys[tail] = child
    tail = child
  end
  keys[tail] = root
  weak[1] = root
  for _=1,3 do collectgarbage('step',0) end
  check(root)
end
collectgarbage('generational')
for i=1,128 do
  collectgarbage()
  populate()
  collectgarbage()
  assert(saved and finalized == i)
  check(saved)
  collectgarbage('incremental')
  collectgarbage()
  check(saved)
  saved = nil
  collectgarbage('generational')
  collectgarbage()
  collectgarbage()
  assert(next(keys)==nil and finalized==i)
end
print('ephemeron cycles',finalized)

-- Exercise short arrays, full tag blocks and partial blocks. Strings
-- stay alive through weak values, while unrooted tables must disappear.
local function fill(n)
  local strong, weak = {}, setmetatable({}, {__mode = "v"})
  for i = 1, n do
    strong[i] = {i}
    weak[i] = {i}
  end
  weak[n] = string.rep("x", 80 + n)
  return strong, weak
end
for _, mode in ipairs{"incremental", "generational"} do
  collectgarbage(mode)
  for _, n in ipairs{2, 7, 8, 9, 31, 32, 33, 63, 64, 65} do
    local strong, weak = fill(n)
    collectgarbage("collect")
    for i = 1, n - 1 do
      assert(strong[i][1] == i and weak[i] == nil)
    end
    assert(strong[n][1] == n and weak[n] == string.rep("x", 80 + n))
  end
end
