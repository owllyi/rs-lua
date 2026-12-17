for _, cancel in ipairs{false, true} do
  local cause, replacement, log = {}, {}, {}
  local function guard(id)
    return setmetatable({}, {__close=function(_, err)
      log[#log+1] = {id, err}
      if id == 2 then error(replacement) end
    end})
  end
  local co = coroutine.create(function()
    local outer <close> = guard(1)
    local ok, err = pcall(function()
      local inner <close> = guard(2)
      T.testC("yield 1", 10, cause)
      error(cause)
    end)
    assert(not ok and err == replacement)
    error(err)
  end)
  local ok, obj = coroutine.resume(co)
  assert(ok and obj == cause and #log == 0)
  collectgarbage()
  if not cancel then
    ok, obj = coroutine.resume(co)
    assert(not ok and obj == replacement)
  end
  ok, obj = coroutine.close(co)
  assert(not ok and obj == replacement)
  assert(coroutine.close(co) and #log == 2)
  assert(log[1][1] == 2 and log[2][1] == 1)
  assert(log[1][2] == (not cancel and cause or nil))
  assert(log[2][2] == replacement)
end
