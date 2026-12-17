local function run()
  local closed = 0
  local mt = {__close=function() closed=closed+1 end}
  local function relay(a,b,c,d,...)
    local token <close> = setmetatable({},mt)
    collectgarbage()
    return a,b,c,d,...
  end
  local function capture(...) return table.pack(...) end
  local x = {}
  local r = capture(relay(x))
  assert(r.n == 4 and r[1] == x and r[2] == nil and r[3] == nil and r[4] == nil)
  r = capture(relay(nil,x,false,nil,3,nil,5))
  assert(r.n == 7 and r[2] == x and r[3] == false and r[5] == 3 and r[6] == nil and r[7] == 5)
  assert(closed == 2)
  local function many(n)
    if n == 0 then return end
    if n == 1 then return x end
    return 1,2,3,4,5,6,7,8,9,10
  end
  for i=1,100 do
    local a,b,c,d,e,f,g,h = many(2)
    assert(a==1 and b==2 and c==3 and d==4 and e==5 and f==6 and g==7 and h==8)
    a,b,c,d = many(1)
    assert(a==x and b==nil and c==nil and d==nil)
    a,b = many(0)
    assert(a==nil and b==nil)
    many(2)
  end
  local weak=setmetatable({}, {__mode='v'})
  local function stash(t) weak[1]=t end
  stash({})
  collectgarbage()
  collectgarbage()
  assert(weak[1]==nil)
end
for _,mode in ipairs{'incremental','generational'} do
  collectgarbage(mode)
  run()
  local calls = 0
  debug.sethook(function() calls=calls+1 end,'cr')
  run()
  debug.sethook()
  assert(calls>0)
end
