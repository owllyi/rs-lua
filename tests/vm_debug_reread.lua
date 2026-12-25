-- The >options allocation in db_getinfo can run a finalizer. Its write to
-- the active C argument must be visible to the following lua_pushvalue.
local function first() end
local function second() end
local happened, changed
local function finalize()
  happened = true
  local _, v = debug.getlocal(2, 1)
  if v == first then changed = debug.setlocal(2, 1, second) end
end
local opts = string.rep("f", 200000)
collectgarbage("incremental")
collectgarbage("param", "stepmul", 1000)
collectgarbage("param", "stepsize", 100000)
collectgarbage("collect")
collectgarbage("stop")
do
  local x = setmetatable({}, { __gc = finalize })
  x = nil
end
collectgarbage("restart")
for i = 1, 50 do
  local info = debug.getinfo(first, opts)
  if happened then
    assert(changed and info.func == second, "getinfo used the old function")
    return
  end
end
error("finalizer did not run")
