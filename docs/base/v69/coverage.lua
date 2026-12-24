-- Use the official interpreter for a workload census, separate from timing.
local s=assert(io.open(arg[1])):read("a")
s=assert(s:match("^(.-)local fn=assert%(cases%[case%]%)"))
local cases=assert(load(s.." return cases"))()
local names={}
for k in s:match("^(.-)function cases.dkjson"):gmatch("function cases%.(%w+)%(") do
  names[#names+1]=k
end
assert(#names==28)
print("case,calls_C,calls_Lua,type,abs,checksum,top,top_count")
for _,name in ipairs(names) do
  local c,l,t,a=0,0,0,0
  local freq={}
  local f=cases[name]
  debug.sethook(function()
    local i=debug.getinfo(2,"Sf")
    if i.func==debug.sethook then return end
    if i.what=="C" then c=c+1 freq[i.func]=(freq[i.func] or 0)+1 else l=l+1 end
    if i.func==type then t=t+1 end
    if i.func==math.abs then a=a+1 end
  end,"c")
  local result=f(17)
  debug.sethook()
  assert(f(17)==result)
  local top,n="-",0
  for fn,count in pairs(freq) do
    local label="other"
    for _,lib in ipairs({_G,math,string,table,coroutine}) do
      for key,value in pairs(lib) do if fn==value then label=key end end
    end
    if fn==select(1,ipairs({})) then label="ipairs_iter" end
    if count>n or (count==n and label<top) then top,n=label,count end
  end
  print(table.concat({name,c,l,t,a,result,top,n},","))
end
