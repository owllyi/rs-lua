-- Classify delimiters by byte as in a string-based scanner.
local text = ('{"a":12, "b":"a\\b"}\n'):rep(250)
local weights = {[' ']=1, ['"']=2, [',']=3, [':']=4}
local sum = 0
for pass = 1, 150 do
  for j = 1, #text do
    sum = sum + (weights[text:sub(j, j)] or 0)
  end
end
assert(sum == 900000)
return sum
