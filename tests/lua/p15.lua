local x=1
local t = setmetatable({}, {
    __index=function(t,k) return x end,
    __newindex=function(t,k,v) x=v end
})
local sum=0
for i=1,500000 do
    t.x=i
    sum=sum+t.x
end
return sum
