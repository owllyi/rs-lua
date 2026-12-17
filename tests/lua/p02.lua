local a, b = 1, 11
for i = 9000000, 1, -1 do
  a = a + b
  b = b + i
  a = i + a
end
return b + a
