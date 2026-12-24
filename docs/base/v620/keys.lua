local t={1,2,a=1,e=2,i=3,m=4}
local seen=0
setmetatable(t,{__newindex=function(o,k,v) seen=seen+1 rawset(o,k,v) end})
local function put(k,v) t[k]=v end
for _,k in ipairs({1,2.0,"a","e","i","m"}) do
 put(k,false)
 assert(t[k]==false)
 put(k,nil)
 put(k,{k})
 assert(t[k][1]==k)
end
assert(seen==6)
for _,k in ipairs({0,-1,math.maxinteger,math.mininteger,1.5,string.rep("m",80)}) do
 put(k,k)
 assert(t[k]==k)
end
assert(seen==12)
for _,mode in ipairs({"incremental","generational"}) do
 collectgarbage(mode)
 collectgarbage("collect")
 for j=1,10000 do
  t.e={j}
  put(2,{j})
  collectgarbage("step",1)
  assert(t.e[1]==j and t[2][1]==j)
 end
end
local proxy=setmetatable({},{__newindex=t})
proxy.a=17
assert(t.a==17)
print("ok")
