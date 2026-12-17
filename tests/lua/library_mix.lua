-- Project fixture, independent of the upstream Lua test suite.
local s = table.concat({"A", utf8.char(0x4f60, 0x597d), string.char(0), "Z"})
assert(utf8.len(s) == 5 and #s == 9)
local codes = {}
for position, code in utf8.codes(s) do
  assert(utf8.offset(s, #codes + 1) == position)
  codes[#codes + 1] = code
end
assert(utf8.char(table.unpack(codes)) == s)
local n = 0
for c in string.gmatch(s, utf8.charpattern) do
  n = n + 1
  assert(c == utf8.char(codes[n]))
end
assert(n == 5)

local fmt = ">I2I2"
local t = table.pack(string.unpack(fmt, string.pack(fmt, codes[2], codes[3])))
assert(t.n == 3 and t[1] == 0x4f60 and t[2] == 0x597d and t[3] == 5)

local r, count = string.gsub("x:9 y:16", "(%a):(%d+)", function(k, v)
  return string.format("%s=%d", string.upper(k), math.sqrt(tonumber(v)))
end)
assert(r == "X=3 Y=4" and count == 2)

table.sort(codes, function(a, b) return a > b end)
assert(math.max(table.unpack(codes)) == codes[1] and codes[5] == 0)
assert(utf8.char(table.unpack(codes)) == utf8.char(0x597d, 0x4f60) .. "ZA\0")

local ok, why = pcall(string.char, 256)
assert(not ok and string.find(why, "value out of range", 1, true))
local original, mapped, calls = {}, {}, 0
local success, err = xpcall(function()
  return string.gsub("ab", ".", function() error(original, 0) end)
end, function(e)
  calls = calls + 1
  assert(e == original)
  return mapped
end)
assert(not success and err == mapped and calls == 1)
print("OK")
