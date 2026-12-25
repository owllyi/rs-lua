-- Bounded differential workload. Never depend on tostring's pointer spellings.
local lo,hi=math.mininteger,math.maxinteger
local nan,inf=0/0,math.huge
local big=9007199254740992
local values={lo,lo+1,-big-1,-big,-big+1,-2,-1,0,1,2,big-1,big,big+1,hi-1,hi,
  -inf,-0x1p63,-0x1p53,-1.5,-0.0,0.0,0x1p-1074,1.5,0x1p53,0x1.fffffffffffffp62,
  0x1p63,inf,nan,"","a","a\0","a\0b","a\0c","7","-1.25",false,true,{}}
local function compare(a,b)
  return a==b,a~=b,a<b,a<=b,a>b,a>=b
end
local function show(n)
  if math.type(n)=="integer" then return "i"..n end
  return n~=n and "nan" or "f"..string.format("%a",n)
end
local function series(a,b,c)
  local list={}
  for x=a,b,c do
    list[#list+1]=show(x)
    if #list==4 then break end
  end
  return table.concat(list,",")
end
for i,a in ipairs(values) do
  for j,b in ipairs(values) do
    print("cmp",i,j,pcall(compare,a,b))
  end
end
local limits={lo,lo+1,-big-1,-2,-0.0,0,2,big+1,hi-1,hi,-inf,inf,nan,
  -2.5,2.5,0x1p63,-0x1.0000000000001p63,"3","-3.125","bad",false}
local steps={lo,-2,-1,0,1,2,hi,-1.5,-0.0,0.5,inf,-inf,nan,"2","bad",false}
for i,a in ipairs(limits) do
  for j,b in ipairs(limits) do
    for k,c in ipairs(steps) do
      print("for",i,j,k,pcall(series,a,b,c))
    end
  end
end
