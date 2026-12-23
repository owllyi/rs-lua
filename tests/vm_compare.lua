-- A completed comparison consumes its paired jump. After a yield,
-- luaV_finishOp leaves a taken jump to the next ordinary fetch.
local comparisons = {
  function(x,y) if x == y then return 1 else return 0 end end,
  function(x,y) if x <  y then return 1 else return 0 end end,
  function(x,y) if x <= y then return 1 else return 0 end end,
  function(x)   if x <  3 then return 1 else return 0 end end,
  function(x)   if x <= 3 then return 1 else return 0 end end,
  function(x)   if x >  3 then return 1 else return 0 end end,
  function(x)   if x >= 3 then return 1 else return 0 end end,
  function(x,y) if x ~= y then return 0 else return 1 end end,
}
for idx, compare in ipairs(comparisons) do
  for _, pause in ipairs{false, true} do
    for _, result in ipairs{false,true} do
      local calls, events = 0, 0
      local function method()
        calls = calls + 1
        if pause then coroutine.yield("compare") end
        return result
      end
      local x = setmetatable({}, {__lt=method, __le=method, __eq=method})
      local co = coroutine.create(compare)
      debug.sethook(co, function()
        if debug.getinfo(2, "f").func == compare then events = events + 1 end
      end, "", 1)
      local ok, v = coroutine.resume(co, x, {})
      if pause then
        assert(ok and v == "compare")
        collectgarbage()
        ok, v = coroutine.resume(co)
      end
      assert(ok and v == (result and 1 or 0) and calls == 1)
      local taken = result == (idx == 8)
      assert(events == (pause and taken and 4 or 3), idx .. "/" .. events)
    end
  end
end
