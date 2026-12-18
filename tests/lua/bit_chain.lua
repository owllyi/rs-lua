-- Mix register and immediate shifts across a call boundary.
local function fold(a, b, shift)
  return ((a ~ b) >> shift) | (a << 5)
end
local x = 17
for i=1,600000 do
  local y = fold(x, i, i & 7)
  x = ((y << 3) ~ (y >> 11)) + i
end
return x
