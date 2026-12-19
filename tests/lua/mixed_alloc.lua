-- Reserve both parts before populating the constructor.
local ring, sum = {}, 0
for i=1,100000 do
  local v = {i,-i, id=i, name="item", enabled=true, parent=false,
             a=1,b=2,c=3,d=4,e=5,f=6,g=7,h=8}
  ring[1+i%128] = v
  sum = sum + v.id + v[2] + v.h
end
collectgarbage("collect")
assert(sum == 800000 and ring[33][1] == 100000)
return sum
