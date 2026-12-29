-- Compare returned types, count, exact values and protected errors. No external I/O.
local seen={}
local function show(v)
  local k=type(v)
  if k=='string' then return 's'..(v:gsub('[^%w%p ]', function(c) return ('%%%02x'):format(c:byte()) end)) end
  if k=='number' then return math.type(v):sub(1,1)..(v~=v and 'nan' or math.type(v)=='float' and string.format('%a',v) or tostring(v)) end
  if k=='nil' or k=='boolean' then return tostring(v) end
  return k
end
local function probe(key,fn,...)
  local r=table.pack(pcall(fn,...))
  seen[key]=(seen[key] or 0)+1
  local out={key,tostring(seen[key])}
  for i=1,r.n do out[#out+1]=show(r[i]) end
  print(table.concat(out,'\t'))
end
local samples={'','abc','\0','a\0a\0b','ß中😀','\255','\128','\192\128','\224\160','\237\160\128','\244\144\128\128','a\128z','\252\132\128\128\128\128'}
for _,s in ipairs(samples) do
  for i=-#s-2,#s+2 do
    for _,j in ipairs{-#s-1,-2,-1,0,1,2,#s,#s+1} do
      probe('string.sub',string.sub,s,i,j)
      probe('string.byte',string.byte,s,i,j)
      probe('utf8.len',utf8.len,s,i,j,false)
      probe('utf8.len_lax',utf8.len,s,i,j,true)
      probe('utf8.offset',utf8.offset,s,j,i)
      probe('utf8.codepoint',utf8.codepoint,s,i,j)
      probe('utf8.codepoint_lax',utf8.codepoint,s,i,j,true)
    end
    for _,pat in ipairs{'','a','%z','[a-z]+','%f[%w]','()a()','[%z-a]*','%b()','^a','()$','%d+','[','%'} do
      probe('string.find',string.find,s,pat,i)
      probe('string.match',string.match,s,pat,i)
    end
  end
  for _,p in ipairs{'a','%z','^','()','(.)','a*','%a+','[%z-a]','%f[%w]'} do
    for _,r in ipairs{'%0','%1','%%','%2','x'} do probe('string.gsub',string.gsub,s,p,r,3) end
  end
  for _,fmt in ipairs{'%q','%.2s','%s','%10s','%c'} do probe('string.format_text',string.format,fmt,s) end
  for _,fmt in ipairs{'<I1','>i2','<i4','!8xI2','I8','z','s1','s2','c2'} do
    probe('string.unpack',string.unpack,fmt,s)
  end
end
local nums={0,1,-1,0.0,-0.0,0.5,-0.5,1.5,-1.5,255,256,2147483647,2147483648,-2147483649,9007199254740993,math.mininteger,math.maxinteger,math.huge,-math.huge,0/0,'1',false,{}}
for _,n in ipairs(nums) do
  for _,name in ipairs{'abs','acos','asin','atan','ceil','cos','deg','exp','floor','frexp','log','max','min','modf','rad','sin','sqrt','tan','tointeger','type'} do probe('math.'..name,math[name],n) end
  for _,m in ipairs{0,1,-1,1.5,33,'9'} do
    for _,name in ipairs{'fmod','ldexp','max','min','ult','log','atan'} do probe('math.'..name,math[name],n,m) end
  end
  for _,fmt in ipairs{'%d','%u','%o','%x','%q','%.4f','%a','%g','%e','%+08d','%c'} do probe('string.format_number',string.format,fmt,n) end
  for _,fmt in ipairs{'<I1','>i2','!4i4','I4','<i8','>d','f','n','i16'} do probe('string.pack',string.pack,fmt,n) end
  for _,name in ipairs{'type','rawlen','tonumber','select','getmetatable'} do probe('base.'..name,_G[name],n) end
  probe('utf8.char',utf8.char,n)
end
for _,s in ipairs{'','+','-','1e2','0x10','-0XEp-4','5\0','-ff','1.0','  +22  ','nan','0x1.','0 x 10','\f\t77\v','9223372036854775808','18446744073709551616','1e-999'} do
  probe('base.tonumber',tonumber,s)
  for base=1,37 do probe('base.tonumber2',tonumber,s,base) end
end
local function movetest(first,last,d)
  local q={4,7,11,12,16}; table.move(q,first,last,d)
  local result={}
  for n=-4,12 do result[#result+1]=tostring(q[n]) end
  return table.concat(result,',')
end
for i=-3,8 do for j=-2,7 do
  probe('table.unpack',table.unpack,{1,false,3,4,5},i,j)
  probe('table.concat',table.concat,{1,'x',3,4,5},'|',i,j)
  for d=-2,5 do probe('table.move',movetest,i,j,d) end
end end
for _,s in ipairs{'!%Y-%m-%d %X','!*t','!%c','!%U','!%g','!%z','!%%','!%Q','!%Ec','!%Od','!%','!%a\0ignored'} do
  for _,n in ipairs{-100000,-1,0,1,1672531200,2147483648} do probe('os.date',os.date,s,n) end
end
for _,val in ipairs{1,'',false,{},io.stdin,type,coroutine.running()} do
  probe('io.type',io.type,val);probe('coroutine.status',coroutine.status,val);probe('coroutine.isyieldable',coroutine.isyieldable,val)
  probe('debug.getmetatable',debug.getmetatable,val)
  for _,opt in ipairs{'S','r','u','f','L','z',''} do probe('debug.getinfo',debug.getinfo,val,opt) end
end
for _,key in ipairs{'a','abc.abc','x.y.z','__dummy','a\0b'} do
  probe('package.searchpath',package.searchpath,key,'not-present/?.lua;other/?.lua')
end
