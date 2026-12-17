local original=type
local function exercise()
  local t=setmetatable({}, {__name="custom"})
  for i=1,300 do
    local a,b=type(t, false)
    assert(a=="table" and b==nil)
    assert(type(nil)=="nil" and type(false)=="boolean")
    assert(type(1)=="number" and type(1.25)=="number")
    assert(type("")=="string" and type(("x"):rep(60))=="string")
    assert(type(type)=="function" and type(exercise)=="function")
    assert(type(coroutine.running())=="thread" and type(io.stdout)=="userdata")
    type(t)
    if i%11==0 then collectgarbage("step",1) end
  end
  assert(not pcall(function() local x=type() end))
  type=function() return "changed" end
  assert(type(t)=="changed" and original(t)=="table")
  type=original
end
for _,mode in ipairs{"incremental","generational"} do
  collectgarbage(mode)
  exercise()
  local seen=false
  debug.sethook(function()
    if debug.getinfo(2,"f").func==original then seen=true end
  end,"c")
  exercise()
  debug.sethook()
  assert(seen)
  print(mode,"ok")
end
