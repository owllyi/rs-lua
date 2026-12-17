-- Observe outside __gc: callback errors otherwise only produce warnings.
local function trial(rearm)
  local keys = setmetatable({}, {__mode="k"})
  local values = setmetatable({}, {__mode="v"})
  local events, saved, checked = {}, nil, 0
  local mt = {}
  function mt.__gc(o)
    events[#events+1] = o.id
    if o.id == 2 then
      if values[1] == nil and keys[o].back == o then checked = checked + 1 end
      if checked <= 2 then
        saved = o
        if rearm and checked == 1 then setmetatable(o, mt) end
      end
    end
  end
  local function create()
    local a, b, c = {}, {}, {}
    a.id, b.id, c.id = 1, 2, 3
    setmetatable(c, mt)
    setmetatable(b, mt)
    setmetatable(a, mt)
    keys[b], values[1] = {back=b}, b
  end
  create()
  collectgarbage()
  assert(table.concat(events) == "123" and checked == 1 and saved.id == 2)
  collectgarbage()
  assert(keys[saved].back == saved and values[1] == nil)
  values[1] = saved
  saved = nil
  collectgarbage()
  if rearm then
    assert(table.concat(events) == "1232" and checked == 2 and saved.id == 2)
    saved = nil
  end
  collectgarbage()
  assert(next(keys) == nil and next(values) == nil)
  assert(table.concat(events) == (rearm and "1232" or "123"))
end
for _,mode in ipairs{"incremental","generational"} do
  collectgarbage(mode)
  collectgarbage("stop")
  for i=1,128 do trial(i%2==0) end
  collectgarbage("restart")
  print(mode, "128 finalization cycles passed")
end

-- A failing callback must not interrupt the queue. Resolve __gc at call time.
for _,mode in ipairs{"incremental","generational"} do
  collectgarbage(mode)
  collectgarbage("stop")
  for round=1,128 do
    local trace = {}
    local function record(id) trace[#trace+1] = id end
    local cancel = {__gc=function() record("cancelled") end}
    local swap = {__gc=function() record("stale") end}
    local function build()
      setmetatable({}, {__gc=function() record("tail") end})
      setmetatable({}, cancel)
      setmetatable({}, swap)
      setmetatable({}, {__gc=function()
        record("head")
        cancel.__gc = nil
        swap.__gc = function() record("replacement") end
        error("expected finalizer failure", 0)
      end})
    end
    build()
    collectgarbage()
    collectgarbage()
    assert(table.concat(trace, ",") == "head,replacement,tail")
  end
  collectgarbage("restart")
  print(mode, "128 queue mutation cycles passed")
end
