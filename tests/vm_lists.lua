-- Exercise fixed batches, an open final batch and both sides of vC's
-- ten-bit boundary. A hash slot becomes an array element on expansion.
for _, mode in ipairs{"incremental", "generational"} do
  collectgarbage(mode)
  for _, n in ipairs{0,1,49,50,51,1023,1024,1025,1100} do
    local src = {"local o = {}; return o, {m=o,[4096]=o,["..(n+2).."]=o,"}
    for i=1,n do src[#src+1] = (i%3 == 0 and "nil" or tostring(i)) .. "," end
    src[#src+1] = "...}"
    local build = assert(load(table.concat(src), "=list"))
    for _, f in ipairs{build, assert(load(string.dump(build, true)))} do
      local o,t = f(false, nil, 73)
      collectgarbage()
      assert(t.m == o and t[4096] == o)
      for j=1,n do
        if j%3 == 0 then assert(t[j] == nil) else assert(t[j] == j) end
      end
      assert(t[n+1] == false and t[n+2] == nil and t[n+3] == 73)
      local seen = 0
      for k in pairs(t) do
        assert(k ~= n+2)
        seen = seen + 1
      end
      assert(seen == n - n//3 + 4)
      local other, short = f()
      assert(short[n+1] == nil and short[n+2] == other)
    end
  end
end

-- A hook may replace the constructor register before a fixed SETLIST.
local function pair() return {11, 22} end
local other = {label = "keep", [12]=7}
local calls = 0
debug.sethook(function()
  if debug.getinfo(2, "f").func == pair then
    calls = calls + 1
    if calls == 4 then
      assert(debug.setlocal(2, 1, other))
    end
  end
end, "", 1)
local result = pair()
debug.sethook()
assert(result == other and result[1] == 11 and result[2] == 22)
assert(result.label == "keep" and result[12] == 7)
