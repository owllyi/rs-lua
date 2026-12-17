-- Preserve the exact caller, argument index, and wording across entry paths.
local seen = 0
local function report(ok, msg)
  assert(not ok and type(msg) == "string")
  seen = seen + 1
  print(seen, string.format("%q", msg))
end

local tagged = setmetatable({}, {__name="Calendar\0hidden"})
for _, value in ipairs{false, {}, tagged, function() end, coroutine.create(function() end)} do
  for _, f in ipairs{
    os.date, os.difftime, os.execute, os.getenv, os.remove, os.rename, os.setlocale,
  } do
    report(pcall(f, value))
    report(pcall(function() f(value) end))
    local mod = {alias=f}
    report(pcall(function() mod.alias(value) end))
    report(pcall(function() mod:alias() end))
    local call = setmetatable({}, {__call=f})
    report(pcall(function() call() end))
  end
end
for _, f in ipairs{
  function() os.difftime() end,
  function() os.difftime(1) end,
  function() os.difftime(0, 1.5) end,
  function() os.date("!*t", true) end,
  function() os.date("%?", 0) end,
  function() os.date("%", 0) end,
  function() os.date("!%q\0x", 0) end,
  function() os.date("!%E?", 0) end,
  function() os.date("!%Y", math.maxinteger) end,
  function() os.setlocale(nil, "invalid\0ignored") end,
  function() os.setlocale(nil, false) end,
  function() os.time(false) end,
  function() os.time({}) end,
  function() os.time({year=2026}) end,
  function() os.time({year=2026, month=12}) end,
  function() os.time({year=2026, month=.5, day=1}) end,
  function() os.time({year=math.mininteger, month=1, day=1}) end,
  function() os.time({year=math.maxinteger, month=1, day=1}) end,
} do report(pcall(f)) end
assert(seen==193)
