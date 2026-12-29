for _,mode in ipairs{"incremental","generational"} do
 collectgarbage(mode)
 local f=ipairs({})
 local a=setmetatable({false,2,nil,4},{__index=function(t,k) if k==3 then collectgarbage();return 'x' end end})
 for i,v in ipairs(a) do print(i,v) end
 for _,i in ipairs{0,1,2,3,4,"1",1.0,1.5,math.maxinteger,math.mininteger} do
  local ok,k,v=pcall(f,a,i)
  if ok then print(k,v) else print('err') end
 end
 local t={};for i=1,80 do t[i]=i end
 for i,v in pairs(t) do t[i]=nil end
 assert(next(t)==nil)
 for _,i in ipairs{0,1,9,10,99,100,math.mininteger,math.maxinteger} do print(i,tostring(i),'SKU'..i) end
 local j=42
 for i=1,10000 do
  j=j*6364136223846793005+1
  assert(tostring(j)==string.format('%d',j))
  print(j..'!')
 end
 for i=0,45 do for k=0,45 do
  local l,r=('a'):rep(i),('\0'):rep(k)
  local x=l..r
  assert(x==table.concat{l,r})
  if k==20 then collectgarbage() end
  assert(#x==i+k)
 end end
 local obj=setmetatable({}, {__concat=function(_,b) collectgarbage();return 'x'..b end})
 assert(obj..17=='x17')
end
