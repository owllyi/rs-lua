local ring, sum = {}, 0
for i = 1, 150000 do
  local row = {
    i, 2, 3, 4, 5, 6, 7, 8,
    9, 10, 11, 12, 13, 14, 15, 16,
    17, 18, 19, 20, 21, 22, 23, 24,
    25, 26, 27, 28, 29, 30, 31, i + 1,
  }
  ring[i % 1024] = row
  sum = sum + row[1] + row[32]
end
collectgarbage("collect")
return sum + ring[0][1]
