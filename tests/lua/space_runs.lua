-- Compare explicit byte sets and locale whitespace on the same inputs.
local find, match = string.find, string.match
local sum = 0
for _,n in ipairs{0,1,3,16,64} do
  local s = ":" .. (" \t\r\n"):rep(n) .. "!"
  for i=1,60000 do
    local a,b = find(s, "^[ \t\r\n]*", 2)
    local c = match(s, "%s*()", 2)
    sum = sum + a + b + c
  end
end
assert(sum == 60000*(25+8*84))
return sum
