-- Exercise retained stack capacity, weak references and finalization together.
local function deep(n)
  if n == 0 then return 0 end
  return 1 + deep(n-1)
end
for _, mode in ipairs{'incremental','generational'} do
  collectgarbage(mode)
  local base, last
  local closed = 0
  local mt = {__gc=function() closed=closed+1 end}
  local weak = setmetatable({}, {__mode='v'})
  local function burst()
    local ok,n = pcall(deep,20000)
    assert(ok and n==20000)
    local co = coroutine.create(function()
      return select('#', table.unpack({},1,150000))
    end)
    local success,count = coroutine.resume(co)
    assert(success and count==150000)
    assert(not pcall(table.unpack, {},1,2000000))
    for i=1,1000 do weak[i]=setmetatable({tostring(i)..mode},mt) end
  end
  for i=1,100 do
    burst()
    for j=1,3 do collectgarbage() end
    assert(closed==i*1000 and next(weak)==nil)
    last=collectgarbage('count')
    if i==10 then base=last end
    if base then assert(last<base+256, last) end
  end
  print(mode,closed,base,last)
end
