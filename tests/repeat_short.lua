-- Batch only deterministic, short-running chunks. Check every invocation.
local case = arg[1]
assert(case == "p01" or case == "p05" or case == "p07")
local repeats = assert(math.tointeger(arg[2]))
assert(repeats > 0)
local run = assert(loadfile("tests/lua/" .. case .. ".lua"))
local expected = run()
collectgarbage("collect")
local start = os.clock()
for i = 1, repeats do
  assert(run() == expected, "inconsistent repeat")
end
local elapsed = os.clock() - start
print(expected, string.format("%.6f", elapsed))
