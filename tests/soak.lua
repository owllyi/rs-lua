-- Single state, CPU seconds (suspension cannot count towards the target).
local duration = assert(tonumber(arg[1] or '86400'))
assert(duration > 0)
local start, report, rounds = os.clock(), 0, 0
local workload = assert(loadfile('tests/stability.lua'))
local function rss()
  local f = assert(io.open('/proc/self/status'))
  local kb = assert(f:read('a'):match('VmRSS:%s*(%d+)'))
  f:close()
  return tonumber(kb)
end
local base
repeat
  workload()
  rounds = rounds + 1
  collectgarbage()
  local kb = rss()
  if rounds == 5 then base = kb end
  if base then assert(kb <= base + 65536, 'RSS growth exceeds 64 MiB') end
  local elapsed = os.clock()-start
  if elapsed >= report or elapsed >= duration then
    print('heartbeat', rounds, elapsed, kb)
    io.flush()
    report = elapsed + 60
  end
until elapsed >= duration
print('PASS', rounds, os.clock()-start)
