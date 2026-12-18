local function extract(v, pos, width)
  return (v >> pos) & ((1 << width) - 1)
end
local function mix(x,y)
  return x&y, x|y, x~y, x<<y, x>>y, x&255, x|256, x~511, x<<3, x>>2, 4<<y
end
local function run()
  for _,x in ipairs{math.mininteger,-1,0,1,math.maxinteger,7.0} do
    for _,y in ipairs{math.mininteger,-65,-64,-1,0,1,63,64,65,math.maxinteger,2.0} do
      print(extract(x,y,6),mix(x,y))
    end
  end
  local calls=0
  local obj=setmetatable({}, {__shr=function(a,b)
    calls=calls+1
    return 255
  end})
  local n=extract(obj,2,6)
  assert(n==63 and calls==1)
  assert(not pcall(extract,1.25,2,6))
  assert(not pcall(extract,1,2,{}))
  local co=coroutine.create(function()
    local t=setmetatable({}, {__band=function() return coroutine.yield(19) end})
    local function f(x,y) return (x>>2)&y end
    local a=f(11,t)
    return a
  end)
  local ok,val=coroutine.resume(co)
  assert(ok and val==19)
  ok,val=coroutine.resume(co,42)
  assert(ok and val==42)
end
run()
debug.sethook(function() end,"cr")
run()
debug.sethook()

-- Reach ordinary dispatch after a call, with and without count hooks.
local function chain()
  local hits=0
  local function identity(v,unused) return v end
  local obj=setmetatable({}, {__shr=function(_,n)
    hits=hits+1
    return 8 >> n
  end})
  for _,x in ipairs{obj,8.0,8} do
    local v=identity(x,{})
    local a=v>>1
    local b=(1<<a)~(a<<2)
    assert(a==4 and b==0)
  end
  assert(hits==1)
end
chain()
debug.sethook(function() end,"",1)
chain()
debug.sethook()
