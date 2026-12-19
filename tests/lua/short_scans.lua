-- Repeatedly enter short integer loops, including immediate exits.
local function scan(text, start, stop)
  for i = start, #text do
    if text:sub(i, i) == stop then return i end
  end
  return #text + 1
end
local total = 0
for i = 1, 100000 do
  total = total + scan("a:b", 2, ":") + scan("123,", 1, ",")
    + scan("a", 2, ":") + scan("42", 1, ",")
end
assert(total == 1100000)
return total
