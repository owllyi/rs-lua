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
