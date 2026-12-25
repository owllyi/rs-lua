for _,mode in ipairs{"incremental","generational"} do
  collectgarbage(mode)
  local x,y=10,100
  local function inc() x=x+1; return x end
  local function second() y=y+2; return y end
  local function alias() x=x+3; return x end
  local child=coroutine.create(function()
    assert(inc()==11)
    coroutine.yield("ready")
    assert(inc()==12)
    assert(alias()==103)
    collectgarbage("collect")
    return second()
  end)
  local ok,r=coroutine.resume(child)
  assert(ok and r=="ready" and x==11)
  debug.upvaluejoin(alias,1,second,1)
  local done=false
  local function finalize()
    local ok,r=coroutine.resume(child)
    done=ok and r==105
  end
  do local obj=setmetatable({},{__gc=finalize}) end
  collectgarbage("collect")
  assert(done and x==12 and y==105 and coroutine.status(child)=="dead")
end

-- A completed store has no result to move. A yielding load immediately
-- after it must still write its result to the original destination.
do
  local events = {}
  local proxy = setmetatable({}, {
    __newindex = function(_, k, v)
      events[#events+1] = k
      assert(coroutine.yield("store", v) == "continue")
    end,
    __index = function(_, k)
      events[#events+1] = k
      local value = coroutine.yield("load")
      return value
    end,
  })
  local child = coroutine.create(function()
    local sentinel = {}
    proxy.field = sentinel
    proxy[4] = sentinel
    local key = "dynamic"
    proxy[key] = sentinel
    return proxy.result == sentinel
  end)
  local ok, tag, token = coroutine.resume(child)
  assert(ok and tag == "store" and type(token) == "table")
  for i = 2, 3 do
    collectgarbage("collect")
    local resumed, name, value = coroutine.resume(child, "continue")
    assert(resumed and name == "store" and value == token)
  end
  local resumed, name = coroutine.resume(child, "continue")
  assert(resumed and name == "load")
  local done, same = coroutine.resume(child, token)
  assert(done and same and coroutine.status(child) == "dead")
  assert(table.concat(events, ",") == "field,4,dynamic,result")
end
