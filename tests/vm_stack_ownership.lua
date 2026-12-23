-- Keep captures on both sides of a to-be-closed slot. The owner may
-- move while the closures survive in a different coroutine.
local function grow(n)
  if n == 0 then collectgarbage('collect'); return 0 end
  return grow(n - 1) + 1
end
local function round(mode, abort)
  collectgarbage(mode)
  local log = {}
  local function close(self, err)
    assert((err ~= nil) == abort)
    log[#log+1] = self.id
    assert(grow(144) == 144)
    assert(self.read() == self.id * 10 + 2)
    if not abort then coroutine.yield(self.id) end
  end
  local meta = {__close = close}
  local function nested(n)
    local value = n * 10
    local function read() return value end
    local guard <close> = setmetatable({id=n, read=read}, meta)
    local more = 1
    local function edit() value = value + more; return value end
    coroutine.yield(edit)
    -- Drop an open capture above the live ones before sweeping.
    local discarded = 7
    local scratch = function() return discarded end
    assert(scratch() == 7)
    scratch = nil
    collectgarbage('collect')
    assert(grow(192) == 192)
    assert(edit() == n * 10 + 2)
    if n == 2 then
      if abort then error('exit', 0) end
      return read()
    end
    return nested(n + 1)
  end
  local co = coroutine.create(function() return nested(1) end)
  local ok, a = coroutine.resume(co)
  assert(ok and a() == 11)
  local ok, b = coroutine.resume(co)
  assert(ok and b() == 21)
  local ok, result = coroutine.resume(co)
  if abort then
    assert(not ok and result == 'exit')
    local closed, err = coroutine.close(co)
    assert(not closed and err == 'exit')
  else
    assert(ok and result == 2)
    ok, result = coroutine.resume(co)
    assert(ok and result == 1)
    ok, result = coroutine.resume(co)
    assert(ok and result == 22)
  end
  assert(#log == 2 and log[1] == 2 and log[2] == 1)
  co = nil
  collectgarbage('collect')
  assert(a() == 13 and b() == 23)
end
for _, mode in ipairs{'incremental', 'generational'} do
  round(mode, false)
  round(mode, true)
end
