-- An empty return and a single nil must remain distinguishable.
local function worker(token)
  local function check(...)
    assert(select("#",...) == 3)
    local a,b,c = ...
    assert(a == nil and b == token and c == nil)
  end
  check(coroutine.yield())
  check(coroutine.yield(nil))
  return nil,token,nil
end
for _,wrapped in ipairs{false,true} do
  local token = {}
  local co = coroutine.create(worker)
  local function resume(...)
    local ok = table.pack(coroutine.resume(co,...))
    assert(ok[1])
    return table.unpack(ok,2,ok.n)
  end
  local run = wrapped and coroutine.wrap(worker) or resume
  assert(select("#",run(token)) == 0)
  collectgarbage("collect")
  local one = table.pack(run(nil,token,nil))
  assert(one.n == 1 and one[1] == nil)
  collectgarbage("collect")
  local final = table.pack(run(nil,token,nil))
  assert(final.n == 3 and final[1] == nil and final[2] == token and final[3] == nil)
  assert(not pcall(run))
end
print("resume arity OK")
