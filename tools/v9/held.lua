-- Linux only. Measure live, suspended threads before and after collection.
local count, depth = tonumber(arg[1]), tonumber(arg[2])
local threads = {}
local function chain(n)
    if n == 0 then coroutine.yield(17) return 0 end
    return chain(n-1) + 1
end
local function sample()
    local heap = collectgarbage("count")
    local file = assert(io.open("/proc/self/status"))
    local status = file:read("a")
    file:close()
    print(heap, status:match("VmRSS:%s*(%d+)"), status:match("VmHWM:%s*(%d+)"))
end
collectgarbage("collect")
sample()
for i=1,count do
    local co = coroutine.create(chain)
    threads[i] = co
    local ok,v = coroutine.resume(co,depth)
    assert(ok and v==17)
end
sample()
collectgarbage("collect")
sample()
for i=1,count do
    local ok,v = coroutine.resume(threads[i])
    assert(ok and v==depth)
    threads[i] = nil
end
collectgarbage("collect")
sample()
