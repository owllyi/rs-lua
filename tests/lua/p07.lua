local counter = 0
local function visit(i)
  counter = counter + i
  return counter
end
local result = 0
for i = 1,2000000 do result = visit(i) end
return result
