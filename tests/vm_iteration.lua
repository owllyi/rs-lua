-- Count only fetches in the loop body function. Normal TFORCALL consumes
-- TFORLOOP directly. After a yield the interpreter fetches it on reentry.
local function loop(iter)
  local sum = 0
  for x in iter do
    sum = sum + x
  end
  return sum
end
local function events(pause)
  local n, count = 0, 0
  local function iter()
    n = n + 1
    if pause then coroutine.yield(n) end
    if n <= 2 then return n end
  end
  local co = coroutine.create(loop)
  debug.sethook(co, function()
    if debug.getinfo(2, "f").func == loop then count = count + 1 end
  end, "", 1)
  local ok, value = coroutine.resume(co, iter)
  if pause then
    for i = 1, 3 do
      assert(ok and value == i and coroutine.status(co) == "suspended")
      ok, value = coroutine.resume(co)
    end
  end
  assert(ok and value == 3 and coroutine.status(co) == "dead")
  return count
end
assert(events(false) == 10)
assert(events(true) == 13)

-- The vararg frame displacement exceeds the next function's slot count.
local function narrow(x) return x end
local function wide(a,b,c,d,e,f,g,h,...)
  return narrow(h)
end
assert(wide(1,2,3,4,5,6,7,8,9,10) == 8)
