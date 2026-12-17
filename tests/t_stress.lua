-- Project-specific stress test using the pinned Lua test driver.
for _, mode in ipairs{"incremental", "generational"} do
  collectgarbage(mode)
  local roots, weak = {}, setmetatable({}, {__mode="v"})
  local owner = T.newuserdata(0, 8)
  collectgarbage()
  for round = 1, 64 do
    local ids = {}
    for i = 1, 8 do
      local child = T.newuserdata(0, 1)
      debug.setuservalue(child, {owner, round, i})
      debug.setuservalue(owner, child, i)
      weak[i] = child
      ids[i] = T.ref(child, roots)
    end
    collectgarbage("step")
    for i = 1, 8 do
      assert(debug.getuservalue(owner, i) == weak[i])
      debug.setuservalue(owner, nil, i)
    end
    collectgarbage()
    for i = 1, 8 do
      local child = T.getref(ids[i], roots)
      assert(child == weak[i])
      local data = debug.getuservalue(child)
      assert(data[1] == owner and data[2] == round and data[3] == i)
      T.unref(ids[i], roots)
    end
    collectgarbage()
    assert(next(weak) == nil)
  end
end
