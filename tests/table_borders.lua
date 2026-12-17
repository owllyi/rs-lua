-- A table with holes may have several borders. Compare the specific
-- result selected by the 5.5.1 implementation and its next lookup.
local function record(t)
  local n = rawlen(t)
  assert(n == #t and select("#", table.unpack(t)) == n)
  assert((n == 0 or t[n] ~= nil) and t[n+1] == nil)
  io.write(" ", n)
end

local function exercise(t)
  record(t)
  t[1] = false
  record(t)
  t[1] = nil
  record(t)
  collectgarbage()
  record(t)
  table.insert(t, "x")
  record(t)
  local removed = table.remove(t)
  io.write(" ", tostring(removed))
  record(t)
  print()
end

for _, mode in ipairs{"incremental", "generational"} do
  collectgarbage(mode)
  exercise({nil, 2, nil, 4, nil, 6})
  exercise({1, nil, nil, 4, 5, nil, 7, 8, nil, 10, 11, 12, 13})
  exercise(table.pack(nil, 2, nil, 4, nil, 6))
  local function named(...args)
    args.n = false
    exercise(args)
  end
  named(nil, 2, nil, 4, nil, 6)
  local function open(...) return {...} end
  exercise(open(nil, 2, nil, 4, nil, 6))

  -- Rehashing can reset a previous length hint even if the array size
  -- stays the same. Ordinary writes preserve it.
  local t = {1, 2, 3, 4, 5, 6, 7, 8}
  record(t)
  t[4] = nil
  record(t)
  for i = 1, 25 do
    t["k"..i] = true
    record(t)
  end
  print()
end
