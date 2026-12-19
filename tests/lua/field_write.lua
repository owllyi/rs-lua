local rows = {}
for i=1,256 do rows[i]={id=0, hidden=false, 0} end
for i=1,500000 do
  local row = rows[i%256+1]
  row.id = i
  row[1] = i*7
  row.hidden = i%3 ~= 0
end
local sum = 0
for i,row in ipairs(rows) do
  local n = 500000 - (500001-i)%256
  assert(row.id == n and row[1] == n*7 and row.hidden == (n%3 ~= 0))
  sum = sum + row.id
end
return sum
