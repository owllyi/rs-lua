local rows, sum = {}, 0
for i=1,256 do rows[i]={id=i, visible=i%3==0, i*7} end
for i=1,500000 do
  local row = rows[i%256+1]
  local value = row.id + row[1]
  if row.visible then sum = sum + value end
end
return sum
