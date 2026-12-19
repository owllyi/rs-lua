-- A greedy range must surrender one digit to the second capture.
local match, sum = string.match, 0
for _,n in ipairs{1,3,10,32,128} do
  local digits = ("7"):rep(n)
  local s = ":" .. digits .. "4!"
  for i=1,30000 do
    local a,b,pos = match(s,"^([0-9]+)([0-9])()!",2)
    assert(a == digits and b == "4" and pos == n+3)
    sum = sum + pos
  end
end
return sum
