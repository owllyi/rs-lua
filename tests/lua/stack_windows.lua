-- Alternate wide and narrow returns through the same caller registers.
local function wide(a,b,c,d)
  return a,b,c,d,b,c,d,a,c,d,a,b,d,a,b,c
end
local function narrow(a,b,c,d)
  return a,b,c,d
end
local sum=0
for i=1,300000 do
  local f=i%2==0 and wide or narrow
  local a,b,c,d,e,g,h,j,k,m,n,p,q,r,s,t=f(i,i+1,i+2,i+3)
  sum=sum+a+d+(e or 0)+(t or 0)
end
return sum
