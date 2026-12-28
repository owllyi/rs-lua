-- Keep an old destination alive while moving young references into it.
local dst = table.create(66)
collectgarbage("collect")
for pos = 1, 65 do
  local src = table.create(64)
  for i = 1, 64 do src[i] = {i} end
  assert(table.move(src, 1, 64, 1, dst) == dst)
  src = nil
  local marker = {}
  table.insert(dst, pos, marker)
  collectgarbage("step", 128)
  assert(#dst == 65 and dst[pos] == marker)
  for i = 1, 65 do
    if i ~= pos then assert(dst[i][1] == (i < pos and i or i - 1)) end
  end
  assert(table.remove(dst, pos) == marker and dst[65] == nil)
  for i, v in ipairs(dst) do assert(v[1] == i) end
  assert(#dst == 64 and next(dst) ~= nil)
end

-- Holes, overlap and an unallocated destination.
local t = table.create(6)
t[1], t[3] = 1, 3
table.move(t, 1, 3, 2, dst)
assert(dst[2] == 1 and dst[3] == nil and dst[4] == 3)
table.move(t, 1, 3, 2)
assert(t[2] == 1 and t[3] == nil and t[4] == 3)
assert(table.move(t, 1, 4, 1, {})[4] == 3)

-- Even with preallocated storage, proxies must observe every access.
local data, log = {1, 2, 3}, {}
local proxy = setmetatable(table.create(8), {
  __len = function() return #data end,
  __index = function(_, k) log[#log+1] = "r"..k; return data[k] end,
  __newindex = function(_, k, v) log[#log+1] = "w"..k; data[k] = v end,
})
table.insert(proxy, 2, 7)
assert(table.remove(proxy, 2) == 7)
assert(table.concat(log) == "r3w4r2w3w2r2r3w2r4w3w4")
assert(select("#", debug.gethook()) == 1 and debug.gethook() == nil)
local function hook() end
debug.sethook(hook, "c")
assert(debug.gethook() == hook)
debug.sethook()
local aux = ipairs({})
local err = {}
local obj = setmetatable({}, {__index=function() error(err) end})
local ok, value = pcall(aux, obj, 0)
assert(not ok and value == err and not pcall(next, {}, "absent"))
print("library ranges OK")

-- Skipping failed starts must preserve the pending prefix, match count,
-- the replacement limit, and late syntax errors.
local function subst(subject, pattern, replacement, limit, expected, count)
  local text, n = string.gsub(subject, pattern, replacement, limit)
  assert(text == expected and n == count)
end
subst("xaaaZaa", "a+", "!", 1, "x!Zaa", 1)
subst("ab", "x?", "!", nil, "!a!b!", 3)
subst("ab", "x*", "!", nil, "!a!b!", 3)
subst("ab", "x-", "!", nil, "!a!b!", 3)
subst("ab", "^b", "!", nil, "ab", 0)
subst("ab\0cd\0", "\0", "!", nil, "ab!cd!", 2)
subst("abcd", "z[", "!", nil, "abcd", 0)
assert(not pcall(string.gsub, "abcz", "z[", "!"))
subst("x@one y@two z@three", "@(%w+)", {one=false,two=2}, nil,
      "x@one y2 z@three", 3)
subst("00ab11ab", "a(b)", function(s)
  collectgarbage("step", 1)
  return (s:gsub("b", "B"))
end, nil, "00B11B", 2)
local token = {}
local ok, err = pcall(assert, false, token)
assert(not ok and err == token and select("#", assert(true, nil, 3)) == 3)
assert(not pcall(type) and type(token) == "table")
