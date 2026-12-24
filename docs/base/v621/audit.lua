local names={}
for k in pairs(table) do names[#names+1]=k end
table.sort(names)
print(table.concat(names,','))
local function show(name,f,...)
 local r=table.pack(pcall(f,...))
 for i=1,r.n do
  if type(r[i])=='table' then r[i]='table' else r[i]=tostring(r[i]) end
 end
 print(name,table.concat(r,'|',1,r.n))
end
for _,name in ipairs(names) do
 local f=table[name]
 show(name,f)
 show(name,f,false)
 show(name,f,{1,2,3},false)
 show(name,f,{1,2,3},1,2,2)
end
local a=table.create(3,2)
a[0]=7 a[1]=9 a[2]=8 a[3]=10
table.move(a,0,2,1)
table.insert(a,2,3)
print(table.remove(a,3),table.concat(a,'/'))
local packed=table.pack(nil,1,nil)
print(packed.n,select('#',table.unpack(packed,1,packed.n)))
local log={}
local p=setmetatable({},{
 __len=function() log[#log+1]='len' return #a end,
 __index=function(_,k) log[#log+1]='r'..k return a[k] end,
 __newindex=function(_,k,v) log[#log+1]='w'..k a[k]=v end})
table.sort(p)
table.insert(p,2,5)
table.remove(p,3)
table.move(p,1,2,2,p)
print(table.concat(p,','),table.unpack(p))
print(table.concat(log,','))
local lo,hi=math.mininteger,math.maxinteger
show('range',table.move,{},lo,hi,1)
show('wrap',table.move,{},1,2,hi)
show('large',table.unpack,{},lo,hi)
show('limit',table.create,-1)
show('hole',table.concat,{1,nil,3},',',1,3)
