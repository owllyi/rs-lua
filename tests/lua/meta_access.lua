-- __index and __newindex may be ordinary closures, including closures
-- pointing to open stack slots in a different suspended thread.
local function proxy(initial)
  local value = initial
  local mt = {
    __index = function(_, _) return value end,
    __newindex = function(_, _, v) value = v end
  }
  local t = setmetatable({}, mt)
  t.probe = 27
  assert(value == 27 and t.probe == value and rawget(t, "probe") == nil)
  return t, function() return value end, mt
end

local function exercise(t, read)
  local target = setmetatable({}, { __index = t, __newindex = t })
  for i = 1, 120 do
    local v = {i, [t] = target}
    target[i] = v
    assert(read() == v and t.x == v and target.other == v)
    if i % 5 == 0 then collectgarbage("step", 2) end
    assert(t[i][1] == i and t[i][t] == target)
  end
  for _, v in ipairs({false, -1, "ok", t, function() end}) do
    t.x = v
    assert(t.y == v and v == read())
  end
  t[5] = nil
  assert(t.x == nil and read() == nil)
end

for _, mode in ipairs({"incremental", "generational"}) do
  collectgarbage(mode)
  local t, read, mt = proxy()
  collectgarbage()
  exercise(t, read)
  local u = assert(io.tmpfile())
  assert(u:close())
  local saved = debug.getmetatable(u)
  debug.setmetatable(u, mt)
  u.foo = 87
  assert(u.foo == 87 and t.other == 87)
  debug.setmetatable(u, saved)

  local thread = coroutine.create(function()
    local value
    coroutine.yield(setmetatable({}, {
      __index = function(_, _) return value end,
      __newindex = function(_, _, v) value = v end
    }), function() return value end)
    return value
  end)
  local ok, suspended, peek = coroutine.resume(thread)
  assert(ok)
  exercise(suspended, peek)
  suspended.test = "saved"
  collectgarbage()
  local success, value = coroutine.resume(thread)
  assert(success and value == "saved")
  exercise(suspended, peek)
  print(mode, "open, closed, suspended")
end

-- Check that hooks still see the original call frames and their arguments.
local t, read, mt = proxy()
for _, mask in ipairs({"cr", "l", "crl", ""}) do
  local trace = {}
  debug.sethook(function(event, line)
    local current = debug.getinfo(2, "f").func
    if current == mt.__index or current == mt.__newindex then
      local _, k = debug.getlocal(2, 2)
      local _, v = debug.getlocal(2, 3)
      trace[#trace + 1] = table.concat({event, tostring(line), tostring(k),
        current == mt.__index and "read" or tostring(v)}, "/")
    end
  end, mask, mask == "" and 1 or 0)
  t.x = 123
  local n = t.y
  debug.sethook()
  assert(n == 123 and #trace > 0)
  print(mask, table.concat(trace, " "))
end

-- A following instruction, changed arity, varargs or a raise has to take
-- the normal path, including intentional writes before a raise.
local v, count
local readers = {
  function() return v end,
  function(_) return v end,
  function(_, _) return v end,
  function(_, _, z) return v, z end,
  function(_, _, ...) return v, ... end,
  function(_, _) local a = v return a + 1 end,
}
local writers = {
  function() v = 1 end,
  function(a) v = a end,
  function(_, k) v = k end,
  function(_, _, x) v = x end,
  function(_, _, _, x) v = x end,
  function(_, _, ...) v = ... end,
}
for i, f in ipairs(writers) do
  mt.__newindex = f
  t[6] = 42
  assert(v == ({1, t, 6, 42, nil, 42})[i])
end
v = 13
for i, f in ipairs(readers) do
  mt.__index = f
  assert(t.a == (i == 6 and 14 or 13))
end
count = 0
mt.__newindex = function(_, _, x) v = x; count = count + 1; error("failed", 0) end
local ok, err = pcall(function() t.x = 55 end)
assert(not ok and err == "failed" and v == 55 and count == 1)
assert(read() == 123)
print("fallbacks", v, count)
