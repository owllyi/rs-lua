-- Each batch contains 256 little-endian records: sensor id, then signed samples.
local role, library, batches = ...
batches = assert(math.tointeger(batches))
local clock = assert(package.loadlib(library, "workload_clock"))
if role == "official_c" or role == "cli_c" or role == "host_c" then
  package.preload.telemetry = assert(package.loadlib(library, "luaopen_telemetry"))
end
assert(package.loaded.telemetry == nil and type(package.preload.telemetry) == "function")
local analyze = require("telemetry").analyze
local frames = {}
for i = 1, 256 do
  local id, total, peak = 1 + i % 16, 0, 0
  local words = {string.pack("<I2", id)}
  for j = 1, 16 + (i * 7) % 49 do
    local x = (i * 3407 + j * 941 + i * j * 37) % 65536 - 32768
    words[j+1] = string.pack("<i2", x)
    total, peak = total + x, math.max(peak, math.abs(x))
  end
  frames[i] = table.concat(words)
  local a, b, c = analyze(frames[i])
  assert(id == a and total == b and peak == c, "incorrect frame " .. i)
end

local function run(n)
  local worker = coroutine.create(function()
    for round = 1, n do
      local buckets = {}
      for id = 1, 16 do buckets[id] = {0, 0} end
      for i = 1, #frames do
        local id, sum, peak = analyze(frames[i])
        local row = buckets[id]
        row[1] = row[1] + sum
        if peak > row[2] then row[2] = peak end
      end
      coroutine.yield(buckets)
    end
  end)
  local digest, last = 0
  for round = 1, n do
    local ok, rows = coroutine.resume(worker)
    assert(ok, rows)
    last = rows
    for id = 1, 16 do
      local row = rows[id]
      digest = (digest * 257 + row[1] * 17 + row[2]) % 2147483647
    end
  end
  assert(coroutine.resume(worker))
  assert(coroutine.status(worker) == "dead")
  return digest, last
end

run(10)
collectgarbage("collect")
local start = clock()
local digest, rows = run(batches)
local elapsed = clock() - start
print(role, elapsed, digest)
for id = 1, 16 do print(id, rows[id][1], rows[id][2]) end
