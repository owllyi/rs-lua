local ring, sum = {}, 0
for i = 1, 300000 do
  local row = {i, 2, 3, 4, 5, 6, 7, i + 1}
  ring[i % 1024] = row
  sum = sum + row[1] + row[8]
end
collectgarbage("collect")
return sum + ring[0][1]
