-- Copy several constant integer keys across a Lua call boundary.
local function transfer(src,dst)
  dst[1]=src[2]
  dst[2]=src[3]
  dst[3]=src[1]
  return dst[1]+dst[2]+dst[3]
end
local a,b,total={1,2,3},{0,0,0},0
for i=1,500000 do
  a[1]=i
  total=total+transfer(a,b)
end
return total
