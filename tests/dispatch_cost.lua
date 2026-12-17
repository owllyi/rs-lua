local function two(a,b) return b,a end
local function returns()
  local a,b=11,19
  for i=1,1500001 do a,b=two(a,b) end
  return a*100+b
end
local cfg={enabled=true,step=3}
local function fields()
  local n=0
  for i=1,1000000 do
    if cfg.enabled then n=n+cfg.step end
  end
  return n
end
local work=assert(({returns=returns,fields=fields})[arg[1]])
collectgarbage()
local start=os.clock()
local n=work()
print(n,string.format('%.6f',os.clock()-start))
