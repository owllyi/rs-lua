-- Time literal sets and ranges across short and long strings. Include
-- misses, late hits, embedded zeros and bytes outside ASCII.
local find = string.find
local sum = 0
for _, size in ipairs{8, 16, 64, 512} do
  local prefix = ("a"):rep(size - 1)
  for _, suffix in ipairs{"a", "\0", "\226", '"'} do
    local s = prefix .. suffix
    for _ = 1, 50000 // size do
      local i = find(s, '[%z\1-\31"\\\127]')
      local j = find(s, "[\194\216\220\225\226\239]")
      sum = sum + (i or 0) + (j or 0)
    end
  end
end
return sum
