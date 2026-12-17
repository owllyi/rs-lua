local values = {}
local x = 0
for i=1,32768 do values[i] = i end
for pass=1,60 do
  for j=1,32768 do x = x + values[j] end
end
return x
