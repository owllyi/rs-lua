local function invalid(slot)
  local count=0
  for i=1.0,4.0 do
    count=count+1
    assert(count==1)
    assert(debug.setlocal(1,slot+2,false))
  end
end
if arg[1]=="guard" then
  for i=1,3 do
    local ok,msg=pcall(invalid,i)
    assert(not ok and tostring(msg):find("invalid 'for' control",1,true),msg)
  end
end
local function test(step)
  local ticks=0
  local function hook() ticks=ticks+1 end
  local n,x=0,0
  debug.sethook(hook,"",1)
  for i=step>0 and -3.0 or 3.0,step>0 and 3.0 or -3.0,step do
    n=n+1
    x=x+i
    assert(n<40)
  end
  debug.sethook()
  assert(n==25 and x==0 and ticks>0)
end
test(0.25)
test(-0.25)
print("ok")
