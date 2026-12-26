-- Diagnostic only. Hook execution can change dispatch and is never timed.
local chunk = assert(loadfile(arg[2], "b"))
local n = 0
local function tick() n = n + 1 end
debug.sethook(tick, "", 1)
chunk()
debug.sethook()
print(n)
