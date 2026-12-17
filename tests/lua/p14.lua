local backing = {x=1}
local t = setmetatable({}, {__index=backing, __newindex=backing})
local sum=0
for i=1,500000 do
    t.x=i
    sum=sum+t.x
end
return sum
