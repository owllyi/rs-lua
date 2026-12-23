-- A completed local update must not call __newindex. A missing key
-- forwards exactly once, even when the method yields before storing it.
local calls = 0
local dest = setmetatable({}, {
  __newindex = function(t, k, v)
    calls = calls + 1
    local resumed = coroutine.yield("store", k, v)
    assert(resumed == k)
    rawset(t, k, v)
  end,
})
local proxy = setmetatable({}, {__newindex = dest})
local keys = {1, "field", 513, "global"}
local function exercise()
  local local_proxy = proxy
  local assign = assert(load("global = 4", "=write", "t", proxy))
  local_proxy[1] = 1
  local_proxy.field = 2
  local_proxy[keys[3]] = 3
  assign()
  for i, k in ipairs(keys) do
    assert(dest[k] == i and rawget(proxy, k) == nil)
    proxy[k] = {i}
    collectgarbage()
    assert(dest[k][1] == i)
  end
  -- Transition from exact integer/float ordering to a yielding
  -- comparison, then back to numeric instructions on the resumed frame.
  local function compare(a, b) return a < b, a <= b end
  local lt, le = compare(9007199254740993, 9007199254740992.0)
  assert(not lt and not le)
  local v = setmetatable({}, {
    __lt = function() return coroutine.yield("lt") end,
    __le = function() return coroutine.yield("le") end,
  })
  lt, le = compare(v, 1)
  assert(not lt and le)
  lt, le = compare(0/0, 1.0)
  assert(not lt and not le)
  lt, le = compare("a\0x", "a\0y")
  assert(lt and le)
  return calls
end
local co = coroutine.create(exercise)
local function step(input, expected)
  collectgarbage()
  local ok, value, k, v = coroutine.resume(co, input)
  assert(ok, value)
  assert(value == expected)
  return k, v
end
local input
for i, key in ipairs(keys) do
  local k, value = step(input, "store")
  assert(k == key and value == i and calls == i)
  input = key
end
step(input, "lt")
step(false, "le")
step(true, 4)
assert(coroutine.status(co) == "dead")
