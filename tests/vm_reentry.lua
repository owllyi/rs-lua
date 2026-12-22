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
