-- Verify call/line order across VARARGPREP, repeated loop lines, a tail
-- call and stripped bytecode. Each event observes the same logical frame.
local code = [[
local function leaf(x)
  return x + 1
end
local function pass(...v)
  return leaf(v[1])
end
local function run(n, ...)
  local sum = ...
  for i = 1, n do
    sum = sum + pass(i)
  end
  return sum
end
return run
]]
local function check(strip, expected)
  local factory = assert(load(code, "=fetch"))
  if strip then factory = assert(load(string.dump(factory, true))) end
  local run = factory()
  local co = coroutine.create(run)
  local events = {}
  debug.sethook(co, function(event, line)
    local info = debug.getinfo(2, "l")
    if event == "line" then assert((line or -1) == info.currentline) end
    events[#events+1] = event:sub(1,1)..info.currentline
  end, "crl")
  local ok, sum = coroutine.resume(co, 2, 10)
  assert(ok and sum == 15)
  assert(table.concat(events, ",") == expected)
end
check(false, "c8,l8,l9,l10,c5,l5,t2,l2,r2,l9,l10,c5,l5,t2,l2,r2,l9,l12,r12")
check(true, "c-1,l-1,c-1,l-1,t-1,l-1,r-1,l-1,c-1,l-1,t-1,l-1,r-1,r-1")
