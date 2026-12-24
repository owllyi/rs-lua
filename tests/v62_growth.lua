local n=tonumber(arg[1])
local cases={
  reuse=function()
    local t,sum={},0
    for i=1,n do t[1]=i; t[2]=i+1; sum=sum+t[2] end
    return sum
  end,
  empty=function()
    local sum=0
    for i=1,n do local t={}; t[1]=i; t[2]=i+1; sum=sum+t[2] end
    return sum
  end,
  sized=function()
    local sum=0
    for i=1,n do local t={nil,nil}; t[1]=i; t[2]=i+1; sum=sum+t[2] end
    return sum
  end,
  list=function()
    local sum=0
    for i=1,n do local t={i,i+1}; sum=sum+t[2] end
    return sum
  end
}
for j=2,#arg do
  local k,mode=arg[j]:match("^(%a+)_(%a+)$")
  local f=assert(cases[k])
  collectgarbage("restart")
  collectgarbage("collect")
  if mode=="stop" then collectgarbage("stop") end
  local start=os.clock()
  local result=f()
  local elapsed=os.clock()-start
  assert(result==n*(n+3)//2)
  print(arg[j],result,elapsed)
end
