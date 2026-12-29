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
