local calls=0
local function hook(event)
  if event=="return" then calls=calls+1 end
end
local function step(t,i)
  if i==0 then
    local n=select("#",table.unpack(t,1,30000))
    assert(n==30000)
    collectgarbage()
  end
  if i<5 then return i+1,i*2 end
end
local function run()
  local sum=0
  for k,v in step,{},0 do sum=sum+k+v end
  return sum
end
debug.sethook(hook,"cr")
assert(run()==35)
debug.sethook()
assert(calls>0)
local cause={}
local closed=false
local function errorloop()
  local guard=setmetatable({}, {__close=function(_,e) closed=e==cause end})
  for k in function() error(cause) end,nil,nil,guard do error("bad") end
end
local ok,err=pcall(errorloop)
assert(not ok and err==cause and closed and run()==35)
print("ok")
