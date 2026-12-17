-- Keep one state alive across batches. No strong references after a batch.
local batches = assert(math.tointeger(arg[1] or 1000))
assert(batches > 0)
local weak = setmetatable({}, {__mode='v'})
local closed = 0
local mt = {__close=function() closed=closed+1 end}
local function worker(i)
  local guard <close> = setmetatable({i},mt)
  coroutine.yield(i)
  if i%4 == 1 then error(guard,0) end
  return guard[1]
end
local function batch()
  for i=1,10000 do
    local co = coroutine.create(worker)
    weak[i] = co
    local ok,n = coroutine.resume(co,i)
    assert(ok and n==i)
    if i%2==0 then
      assert(coroutine.close(co))
    elseif i%4==1 then
      local success,err = coroutine.resume(co)
      assert(not success and err[1]==i)
      local done,reason = coroutine.close(co)
      assert(not done and reason==err)
    else
      local done,result = coroutine.resume(co)
      assert(done and result==i)
    end
  end
end
for b=1,batches do
  collectgarbage(b%2==1 and 'generational' or 'incremental')
  batch()
  collectgarbage()
  collectgarbage()
  assert(next(weak)==nil and closed==b*10000)
  if b%100==0 then print('closed',closed) io.flush() end
end
print('PASS',closed)
