local function flag(v)
  if v then return false end
  return true
end

local function guards()
  local x=true
  for i=1,2000001 do x=flag(x) end
  assert(x==false)
  return 2000001
end

local function suspended()
  local handles={}
  for i=1,20000 do
    local co=coroutine.create(function(x)
      local y=coroutine.yield(x)
      return x+y
    end)
    handles[i]=co
    local ok,x=coroutine.resume(co,i)
    assert(ok and x==i)
  end
  local n=0
  for i,co in ipairs(handles) do
    local ok,x=coroutine.resume(co,i)
    assert(ok)
    n=n+x
  end
  return n
end

local function tables()
  local t={}
  for i=1,180000 do t[i]={i,x=i+1} end
  local n=0
  for _,v in ipairs(t) do n=n+v.x-v[1] end
  return n
end
local work=assert(({guards=guards,suspended=suspended,tables=tables})[arg[1]])
collectgarbage()
local start=os.clock()
local n=work()
print(n,string.format('%.6f',os.clock()-start))
