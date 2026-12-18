local ring, sum = {}, 0
for i = 1, 200000 do
  local row = {i, nil, false, true, {i}, nil, 7, "end"}
  ring[i % 1024] = row
  sum = sum + row[5][1]
end
collectgarbage("collect")
for _, row in pairs(ring) do
  assert(row[1] == row[5][1] and row[2] == nil and row[8] == "end")
end
return sum + ring[0][1]
