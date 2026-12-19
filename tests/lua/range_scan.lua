-- A field can end at a delimiter or at the end of input.
local find, sum = string.find, 0
for _,n in ipairs{0,1,8,32,128} do
  local field = ("7"):rep(n)
  local record = field .. ","
  for i=1,40000 do
    local hit = find(record, "[^0-9]")
    local miss = find(field, "[^0-9]")
    sum = sum + hit + (miss or 0)
  end
end
assert(sum == 40000*(5+169))
return sum
