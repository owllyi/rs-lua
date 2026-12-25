-- Compare the same observable events through GETFIELD and GETTABUP.
local indexes, calls, rewrites = 0, 0, 0
local function original() error("stale callable") end
local function replacement(i, ...)
  calls = calls + 1
  return i, select("#", ...), ...
end
local object = setmetatable({}, {__index=function(_, k)
  assert(k=="read")
  indexes = indexes + 1
  coroutine.yield("lookup")
  return original
end})
local function field(t, i, ...)
  return table.pack(t.read(i, ...))
end
local function up(i, ...)
  return table.pack(object.read(i, ...))
end
for _, caller in ipairs{field, up} do
  for _, n in ipairs{0, 1, 80} do
    local args = {}
    for i=1,n do args[i]=i end
    local co = coroutine.create(function()
      if caller==field then return field(object, 17, table.unpack(args)) end
      return up(17, table.unpack(args))
    end)
    local ok, state = coroutine.resume(co)
    assert(ok and state=="lookup")
    collectgarbage("collect")
    local changed = false
    debug.sethook(co, function()
      if changed or debug.getinfo(2, "f").func ~= caller then return end
      for j=1,12 do
        local name, v=debug.getlocal(2,j)
        if not name then break end
        if v==original then
          assert(debug.setlocal(2,j,replacement))
          changed = true
          rewrites = rewrites + 1
          return
        end
      end
    end, "", 1)
    local done, r=coroutine.resume(co)
    debug.sethook(co)
    assert(done, r)
    assert(changed and coroutine.status(co)=="dead")
    assert(r.n==n+2 and r[1]==17 and r[2]==n)
    for i=1,n do assert(r[i+2]==i) end
    assert(indexes==calls and calls==rewrites)
  end
end
assert(calls==6)
print(indexes,calls,rewrites)
