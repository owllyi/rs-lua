local dir, calls, pairs = ...
calls, pairs = assert(math.tointeger(calls)), assert(math.tointeger(pairs))
package.cpath = dir .. "/?.so"
local clock = assert(package.loadlib(dir .. "/limitc.so", "thread_clock"))
local function load_limit(name)
  local f, source = require(name)
  assert(source == dir .. "/" .. name .. ".so" and type(f) == "function")
  assert(require(name) == f)
  local ok, err = pcall(f, "1", 0, 2)
  assert(not ok and err:find("expected integer", 1, true))
  ok, err = pcall(f, 1, 2, 0)
  assert(not ok and err:find("empty interval", 1, true))
  for _, x in ipairs{math.mininteger, -6, -5, 0, 7, 8, math.maxinteger} do
    local y, changed = f(x, -5, 7)
    local want = math.min(7, math.max(-5, x))
    assert(y == want and math.type(y) == "integer" and changed == (y ~= x))
  end
  return f
end
local c, rust = load_limit("limitc"), load_limit("limitrust")
assert(c ~= rust)
local function batch(f, n)
  local sum, clipped = 0, 0
  local start = clock()
  for i = 1, n do
    local value, changed = f(i % 100, 20, 79)
    sum = sum + value
    if changed then clipped = clipped + 1 end
  end
  local elapsed = clock() - start
  assert(sum == 4950 * (n // 100) and clipped == 40 * (n // 100))
  return elapsed
end
batch(c, 5000)
batch(rust, 5000)
collectgarbage()
for i = 1, pairs do
  local a, b = c, rust
  if i % 2 == 0 then a, b = b, a end
  local a1 = batch(a, calls)
  local b1 = batch(b, calls)
  local b2 = batch(b, calls)
  local a2 = batch(a, calls)
  print(i, a1, b1, b2, a2)
end
return c, rust
