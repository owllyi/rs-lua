-- Exercise discarded, truncated, padded and open results in the same loop.
local function rotate(a,b,c,d) return d,c,b,a end
local function sum(a,b,c,d) return a+b+c+d end
local total=0
for i=1,200000 do
  local a,b,c,d=i,i+1,i+2,i+3
  rotate(a,b,c,d)
  local first=rotate(a,b,c,d)
  local x,y,z,w,empty=rotate(d,c,b,a)
  if empty then error("unexpected extra result") end
  total=total+first+x+y+z+w+sum(rotate(a,b,c,d))
end
return total
