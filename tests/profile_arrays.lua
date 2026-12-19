-- Exercise partial polling blocks, reverse scans and updates independently
-- of the runtime benchmark. Validate each pass against an arithmetic sum.
for _, size in ipairs{511, 1024, 8193, 24575} do
  local data = {}
  for i = 1, size do data[i] = i end
  local expected = size * (size + 1) // 2
  for pass = 1, 24 do
    local forward, reverse = 0, 0
    for i = 1, size do forward = forward + data[i] end
    for i = size, 1, -1 do reverse = reverse + data[i] end
    assert(forward == expected and reverse == expected)
    data[pass] = -pass
    expected = expected - 2 * pass
  end
end
