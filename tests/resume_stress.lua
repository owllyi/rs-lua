-- Exercise nested Lua resume, unlike the C host's unprotected sibling throw.
-- A suspended stack must retain open upvalues until error and close.
local function exercise(depth, id, weak)
  local token, replacement, trace = {}, {}, {}
  weak[id] = token
  local mt = {__close=function(self, err)
    assert(err == token)
    trace[#trace+1] = self.level
    if self.level == 0 then error(replacement, 0) end
  end}
  local function worker(level)
    local guard <close> = setmetatable({level=level}, mt)
    local function read() return guard.level end
    local count = select("#", pcall(table.unpack, {}, 1, 2048))
    assert(count == 2049)
    if level == 0 then
      coroutine.yield(read)
      error(token, 0)
    end
    local child = coroutine.create(worker)
    local yielded, get = coroutine.resume(child, level-1)
    assert(yielded and get() == level-1)
    coroutine.yield(read)
    assert(get() == level-1)
    local success, err = coroutine.resume(child)
    assert(not success and err == token)
    local closed, final = coroutine.close(child)
    assert(not closed and final == (level==1 and replacement or token))
    assert(get() == level-1)
    error(token, 0)
  end
  local root = coroutine.create(worker)
  local ok, get = coroutine.resume(root, depth)
  assert(ok and get() == depth)
  collectgarbage("collect")
  assert(weak[id] == token)
  local resumed, err = coroutine.resume(root)
  assert(not resumed and err == token)
  local closed, final = coroutine.close(root)
  assert(not closed and final == token)
  assert(#trace == depth+1)
  for i,v in ipairs(trace) do assert(v == i-1) end
end
local rounds = tonumber(arg and arg[1]) or 500
assert(rounds >= 500 and rounds % 500 == 0)
for _,mode in ipairs{"incremental","generational"} do
  collectgarbage(mode)
  local weak = setmetatable({}, {__mode="v"})
  local baseline, peak, chains, frames = nil, 0, 0, 0
  for i=1,rounds do
    exercise((i%16)+1, i, weak)
    chains = chains+1
    frames = frames+(i%16)+2
    if i%10 == 0 then
      collectgarbage("collect")
      assert(next(weak) == nil)
      if i%500 == 0 then
        local live = collectgarbage("count")
        baseline = baseline or live
        peak = math.max(peak,live)
        assert(live < baseline+256, live)
        if i%10000 == 0 or i == rounds then
          print(mode, chains, frames, baseline, peak, live)
          io.flush()
        end
      end
    end
  end
  print(mode, rounds, "resume chains OK")
end
