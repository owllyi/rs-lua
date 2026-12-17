return function(grow)
  local x = 39
  local function inc(y) x = x + y; return x end
  local function get() return x end
  grow()
  return inc, get
end
