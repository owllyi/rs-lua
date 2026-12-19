-- Control for byte_slices.lua. Bind once instead of looking up the method.
local sub = string.sub
local text = ('{"a":12, "b":"a\\b"}\n'):rep(250)
local weights = {[' ']=1, ['"']=2, [',']=3, [':']=4}
local sum = 0
for pass = 1, 150 do
  for j = 1, #text do
    sum = sum + (weights[sub(text, j, j)] or 0)
  end
end
assert(sum == 900000)
return sum
