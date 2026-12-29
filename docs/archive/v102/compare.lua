local function emit(ok,...)
 if not ok then print("error"); return end
 local out={}
 for i=1,select("#",...) do
  local x=select(i,...)
  out[i]=type(x)=="string" and string.format("%q",x) or tostring(x)
 end
 print(table.concat(out,"|"))
end
local function iter(s,p,i)
 local out={}
 for v,w in s:gmatch(p,i) do
  assert(#out<=#s+1)
  out[#out+1]=tostring(v)..":"..tostring(w)
 end
 return table.concat(out,",")
end
for _,s in ipairs{"","a","X","X0XX","XabX12X","\0aX\0","^","-","*","?",")","+",("a"):rep(300).."X12"} do
 for _,head in ipairs{"","^","X","X?","X*","X-","X+","X()","()","%a","%f[%a]","\0","*","?","-","+",")","^X","[X]"} do
  for _,tail in ipairs{"","%d+","$","[","%","()","(.-)","%b()","%1"} do
   for _,i in ipairs{-5,0,1,2,#s+1,#s+2} do
    for _,f in ipairs{string.find,string.match,iter} do emit(pcall(f,s,head..tail,i)) end
   end
  end
 end
end
for _,e in ipairs{"<",">"} do
 for n=1,16 do
  for _,c in ipairs{"I","i"} do
   local fmt=e..c..n
   for _,v in ipairs{math.mininteger,math.maxinteger,-129,-128,-1,0,127,128,255,256} do
    emit(pcall(string.pack,fmt,v))
    emit(pcall(string.unpack,fmt,string.pack("<i8i8",v,~v)))
   end
  end
 end
end
