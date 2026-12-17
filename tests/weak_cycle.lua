-- A live key retains its value, which can in turn make another key live.
-- The last value closes the cycle. No member should survive without a root.
local function build(n)
  local links = setmetatable({}, {__mode = "k"})
  local watch = setmetatable({}, {__mode = "v"})
  local root = {id = 1}
  local key = root
  for i = 1, n do
    local successor = i == n and root or {id = i + 1}
    links[key] = {child = successor, id = i}
    watch[i] = key
    watch[n + i] = links[key]
    key = successor
  end
  return root, links, watch
end

local function verify(root, links, watch, n)
  local key = root
  for i = 1, n do
    assert(key == watch[i] and key.id == i)
    local value = links[key]
    assert(value == watch[n + i] and value.id == i)
    key = value.child
  end
  assert(key == root)
end

for _, mode in ipairs({"incremental", "generational"}) do
  collectgarbage(mode)
  for round = 1, 128 do
    local n = 8 + round % 25
    local root, links, watch = build(n)
    collectgarbage("step")
    collectgarbage("collect")
    verify(root, links, watch, n)
    root = nil
    collectgarbage("collect")
    assert(next(links) == nil and next(watch) == nil)
  end
  print(mode, "128 weak-key cycles passed")
end
