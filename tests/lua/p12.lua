local function iterate(n,i)
  i=i+1
  if i<=n then return i,i*i end
end
local sum=0
for k,v in iterate,1000000,0 do sum=sum+v end
return sum
