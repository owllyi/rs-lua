local case, n = arg[1], tonumber(arg[2])
local function report(start,sum)
  print(sum, ("%.6f"):format(os.clock()-start))
end
if case:match("^gc") then
  local mode, size, alloc = case:match("^gc_(%a+)_(%d+)_(%a+)$")
  size = tonumber(size)
  collectgarbage(mode=="gen" and "generational" or "incremental")
  local ring,sum = {},0
  for j=1,size do ring[j]={0,0} end
  collectgarbage("collect")
  if mode=="stop" then collectgarbage("stop") end
  local start=os.clock()
  if alloc=="new" then
    for i=1,n do
      local v={i,i+1}
      ring[(i%size)+1]=v
      sum=sum+v[2]
    end
  else
    for i=1,n do
      local v=ring[(i%size)+1]
      v[1],v[2]=i,i+1
      sum=sum+v[2]
    end
  end
  report(start,sum+ring[1][1])
  return
end
local width=tonumber(case:match("%d+"))
local names={}
for i=1,width do names[i]="x"..i end
local vars=table.concat(names,",")
local args="n,"..vars
local nextargs="n-1,"..vars
local body="if n==0 then return x1 end return "
local function func(name,other)
  return name.."=function("..args..") "..body..other.."("..nextargs..") end "
end
local fn=assert(load("local a,b "..func("a",case:match("self") and "a" or "b")..func("b","a").."return a"))()
local values={}
for i=1,width do values[i]=i end
collectgarbage("collect")
local start=os.clock()
local result=fn(n,table.unpack(values))
report(start,result)
