-- Small deterministic trace for branch simulation and native comparisons.
local rounds = tonumber(arg[1]) or 20000
local function step(t, x)
  if t.enabled and x % 4 ~= 0 then return t.delta+x end
  return x-2
end
local t = {enabled=true,delta=7}
local result = 0
local start = os.clock()
for i=1,rounds do
  t.enabled = i%5 ~= 0
  result = result + step(t, i)
end
assert(rounds%20 == 0 and result == rounds*(rounds+1)//2 + rounds//20*68)
print(result,string.format('%.6f',os.clock()-start))
