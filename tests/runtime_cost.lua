-- Test the actual dispatch/call/collection paths without timing setup.
local x,y,z=7,11,13
local function sum(a,b,c,d) return a+b+c+d end
local function vm()
  local total=0
  for i=1,500000 do total=total+sum(x,y,z,i%7) end
  return total
end
local function call()
  local len=string.len
  local s='a\0bcd'
  local total=0
  for i=1,1500000 do total=total+len(s) end
  return total
end
local function gc()
  local t={}
  local shared=arg[1]=="dense" and {}
  for i=1,500000 do t[i]=shared or i end
  for i=4096,#t,4096 do t[i]={i} end
  collectgarbage()
  local start=os.clock()
  for i=1,100 do collectgarbage() end
  local elapsed=os.clock()-start
  local result=0
  for i=4096,#t,4096 do result=result+t[i][1] end
  return result,elapsed
end
local work=assert(({vm=vm,call=call,gc=gc,dense=gc})[arg[1]])
collectgarbage()
local start=os.clock()
local result,elapsed=work()
print(result,string.format('%.6f',elapsed or os.clock()-start))
