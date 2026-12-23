-- An open return can be shorter or longer than the register window.
-- The closer may suspend twice, with collection between each resumption.
local function suspend(_, err)
  assert(err == nil)
  coroutine.yield("closing")
end

for _, n in ipairs{0, 1, 3, 100} do
  local run = coroutine.wrap(function()
    local a <close> = setmetatable({}, {__close = suspend})
    local b <close> = setmetatable({}, {__close = suspend})
    local function results()
      return table.unpack({a, nil, b}, 1, n)
    end
    return results()
  end)
  for _ = 1, 2 do
    assert(run() == "closing")
    collectgarbage("collect")
  end
  local t = table.pack(run())
  assert(t.n == n)
  if n > 0 then assert(type(t[1]) == "table") end
  if n >= 3 then assert(t[2] == nil and t[3] ~= t[1] and type(t[3]) == "table") end
  for j = 4, n do assert(t[j] == nil) end
end

-- A call hook observes the new frame, without skipping its first opcode.
local seen = 0
local function hook()
  seen = seen + 1
end
local function identity(x) return x end
debug.sethook(hook, "cr")
assert(identity(42) == 42)
debug.sethook()
assert(seen > 0)

-- A return hook can grow the stack while a hidden-vararg frame temporarily
-- exposes its original arguments. Check both sides of a suspended return.
do
  local token = {}
  local function bounce(n, ...)
    if n == 0 then
      assert(coroutine.yield("paused", ...) == token)
    else
      local result = table.pack(bounce(n - 1, ...))
      assert(result.n == 4 and result[1] == token and result[2] == nil)
      assert(result[3] == false and result[4] == n - 1)
    end
    return ..., select(2, ...), select(3, ...), n
  end
  for _, mode in ipairs{"incremental", "generational"} do
    collectgarbage(mode)
    local returns = 0
    local function observe(event)
      if event == "return" and debug.getinfo(2, "f").func == bounce then
        returns = returns + 1
        if returns == 1 or returns == 9 then
          local wide = table.pack(table.unpack({}, 1, 2048 * returns))
          assert(wide.n == 2048 * returns)
          collectgarbage("collect")
        end
      end
    end
    local child = coroutine.create(function()
      debug.sethook(observe, "r")
      local result = table.pack(bounce(16, token, nil, false))
      debug.sethook()
      return table.unpack(result, 1, result.n)
    end)
    local first = table.pack(coroutine.resume(child))
    assert(first[1], first[2])
    assert(first.n == 5 and first[2] == "paused" and first[3] == token)
    assert(first[4] == nil and first[5] == false)
    collectgarbage("collect")
    local last = table.pack(coroutine.resume(child, token))
    assert(last[1], last[2])
    assert(last.n == 5 and last[2] == token and last[3] == nil)
    assert(last[4] == false and last[5] == 16 and returns == 17)
    assert(coroutine.status(child) == "dead")
  end
end
