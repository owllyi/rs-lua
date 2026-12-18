-- Separate small calls exercise named, constant and dynamic keys.
local function name(t) return t.id end
local function first(t) return t[1] end
local function get(t,k) return t[k] end
local function invert(v) return not v end
local row,sum={id=0,7,9},0
for i=1,300000 do
  row.id=i
  local a=name(row)
  local b=first(row)
  local c=get(row,1+i%2)
  if invert(i%3==0) then sum=sum+a+b+c end
end
return sum
