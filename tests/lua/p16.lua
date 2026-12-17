local t={x=1}
local sum=0
for i=1,500000 do
    t.x=i
    sum=sum+t.x
end
return sum
