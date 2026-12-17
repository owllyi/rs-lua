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
