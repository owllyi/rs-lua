-- Short byte scans exercise a backward JMP before the first frame fallback.
local function quoted(text, pos)
  local length = #text
  while pos <= length do
    if text:byte(pos) == 34 then return pos end
    pos = pos + 1
  end
  return 0
end

local sum = 0
for i = 1, 100000 do
  sum = sum + quoted('abc"', 1) + quoted('abc', 1) + quoted('x"', 2)
end
assert(sum == 600000)
return sum
