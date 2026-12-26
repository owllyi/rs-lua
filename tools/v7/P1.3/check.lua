local thread = coroutine.create(assert(loadfile(arg[1])))
for step = 1, 1000 do
  local ok, result = coroutine.resume(thread)
  assert(ok, result)
  if coroutine.status(thread) == "dead" then
    print(step, result, opcode_result)
    return
  end
end
error("did not terminate")
