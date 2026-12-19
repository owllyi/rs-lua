local case,n=arg[1],tonumber(arg[2])
local pad=tonumber(case:match("^pad(%d+)"))
if pad then
  local locals={}
  for i=1,pad do locals[i]="v"..i end
  local prefix=pad==0 and "" or "local "..table.concat(locals,",").." "
  local function body(name,other)
    return name.."=function(n,x) "..prefix.."if n==0 then return x end return "..other.."(n-1,x) end "
  end
  local fn=assert(load("local a,b "..body("a","b")..body("b","a").."return a"))()
  collectgarbage("collect")
  local t=os.clock()
  local result=fn(n,1)
  print(result,("%.6f"):format(os.clock()-t))
  return
end
local ops={
  base="sum=sum+i+1",
  read="local v=ring[j] sum=sum+v[2]",
  write="local v=ring[j] v[1],v[2]=i,i+1 sum=sum+i+1",
  reuse="local v=ring[j] v[1],v[2]=i,i+1 sum=sum+v[2]",
  replace="local v={i,i+1} ring[j]=v sum=sum+v[2]",
  relink="local v=ring[j] v[1],v[2]=i,i+1 ring[j]=v sum=sum+v[2]",
}
local code="local ring,n=... local sum=0 for i=1,n do local j=i%256+1 "..ops[case].." end return sum"
local run=assert(load(code))
collectgarbage("incremental")
local ring={}
for i=1,256 do ring[i]={1,2} end
collectgarbage("collect")
local start=os.clock()
local result=run(ring,n)
print(result,("%.6f"):format(os.clock()-start))
