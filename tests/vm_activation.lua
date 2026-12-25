-- Each of these closures has the same prototype and a different capture.
-- A tail replacement and a suspended call must each use its own closure.
local function factory(tag)
  return function (x)
    local resume = coroutine.yield(tag, x)
    assert(resume == tag)
    return x + tag
  end
end
local functions = {factory(11), factory(23)}
local function replace(f, ...) return f(...) end
local entries, exits = {}, {}
local function hook(kind)
  local f = debug.getinfo(2, "f").func
  if f == functions[1] or f == functions[2] then
    local counts = kind == "return" and exits or entries
    counts[f] = (counts[f] or 0) + 1
    local t = table.pack(table.unpack({}, 1, 2048))
    assert(t.n == 2048)
    collectgarbage()
  end
end
local function worker()
  local total = 0
  for i = 1, 8 do
    local f = functions[1 + i % 2]
    local ok, v
    if i <= 4 then
      ok, v = pcall(replace, f, i)
    else
      ok, v = true, f(i)
    end
    assert(ok and v == i + (i % 2 == 0 and 11 or 23))
    total = total + v
  end
  return total
end
for _, trace in ipairs{false, true} do
  local co = coroutine.create(worker)
  if trace then debug.sethook(co, hook, "cr") end
  local ok, tag, value = coroutine.resume(co)
  for i = 1, 8 do
    assert(ok and tag == (i % 2 == 0 and 11 or 23) and value == i)
    collectgarbage()
    ok, tag, value = coroutine.resume(co, tag)
  end
  assert(ok and tag == 172 and value == nil and coroutine.status(co) == "dead")
end
for _, f in ipairs(functions) do
  assert(entries[f] == 4 and exits[f] == 4)
end
