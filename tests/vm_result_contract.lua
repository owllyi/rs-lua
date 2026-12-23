-- Exercise result adjustment after a fixed return, a general return, a
-- tail replacement, and a C call. The last requested slot must be nil
-- even when that register held a value during the preceding iteration.
local function none() end
local function one() return 11 end
local function many() return 11, nil, 33 end
local function tail() return many() end
local function native() return table.unpack({11, nil, 33}, 1, 3) end
local function caller(n)
  if n == 0 then
    return function(f) f() end
  end
  local names, checks = {}, {}
  for i = 1, n do
    names[i] = "v" .. i
    checks[i] = "assert(" .. names[i] .. " == expected[" .. i .. "])"
  end
  local source = "return function(f, expected) local " .. table.concat(names, ",")
    .. " = f() " .. table.concat(checks, " ") .. " end"
  return assert(load(source, "=result-contract"))()
end

for _, n in ipairs{0, 1, 2, 3, 4, 16, 127, 128, 180} do
  local call = caller(n)
  for _, traced in ipairs{false, true} do
    if traced then debug.sethook(function() end, "r") end
    for _, f in ipairs{many, none, one, tail, native} do
      local expected = table.pack(f())
      assert(expected.n == (f == none and 0 or f == one and 1 or 3))
      if f ~= none then assert(expected[1] == 11) end
      if expected.n == 3 then assert(expected[2] == nil and expected[3] == 33) end
      call(f, expected)
    end
    if traced then debug.sethook() end
  end
end
