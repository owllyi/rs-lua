-- A conversion can open the Lua buffer box before the converted bytes
-- themselves would cross the inline boundary (1024 - 250 on this ABI).
local seen, returns = 0, 0
local function trace(event)
  if event ~= "return" or debug.getinfo(2, "f").func ~= os.date then return end
  returns = returns + 1
  for index = 1, 8 do
    local name, v = debug.getlocal(2, index)
    if not name then break end
    io.write(type(v), " ", type(v) == "string" and #v or "-", " ")
  end
end
local function run(fmt, expected)
  debug.sethook(trace, "r")
  local ok, out = pcall(os.date, "!" .. fmt, 0)
  debug.sethook()
  if expected then
    assert(ok and out == expected)
    print("ok", #out)
  else
    assert(not ok and out:find("invalid conversion specifier", 1, true))
    print("error", string.format("%q",out))
  end
  seen = seen + 1
end
for _, n in ipairs{0, 1, 40, 41, 255, 256, 257, 773, 774, 775, 776, 1023, 1024,
                    1025, 1286, 1287, 1535, 1536, 1537, 2304, 4096, 16385} do
  local prefix = ("ab\0z"):rep(n//4) .. ("x"):rep(n%4)
  run(prefix, prefix)
  run(prefix .. "%Y", prefix .. "1970")
  run(prefix .. "%%\0%T", prefix .. "%\00000:00:00")
  run(prefix .. "%Y" .. prefix, prefix .. "1970" .. prefix)
  run(prefix .. "%")
  run(prefix .. "%?bad\0tail")
  run(("%Y"):rep(n), ("1970"):rep(n))
end
assert(seen == 154 and returns == 110)
print(seen, returns)
