-- Identical generated fragments at both ends, avoiding VM-specific RNGs.
local state=0x12345678
local function pick(n)
  state=(state*1664525+1013904223)&0xffffffff
  return 1+(state>>8)%n
end
local letters={'a','b','c','d','e','f'}
local function name() return letters[pick(#letters)] end
local function mov()
  local x,y=name(),name()
  if pick(5)==5 then return x..'=i' end
  if pick(4)==1 then return x..','..y..'='..name()..','..name() end
  return x..'='..y
end
local ranges={'1,37','1026,1,-1','-155,301,2','math.mininteger+130,math.mininteger,-1',
              'math.maxinteger-70,math.maxinteger','-100,100,3'}
for k=1,3000 do
  local x,y=name(),name()
  local ops={x..'=i+'..x,x..'='..x..'+i',x..'='..y..'+i',x..'='..y..'+'..name(),
             x..'=add('..x..',i)',x..'=add(i,'..x..')',x..'=add(i,'..y..')',
             x..'=acc(i)',x..'=acc('..y..')',x..'=acc(a)',x..'=add('..y..','..name()..')'}
  local code={'local a,b,c,d,e,f=math.maxinteger-9,41,2,math.mininteger+11,3,1',
    'local function acc(x) a=a+x;return a end','local function add(x,y) return x+y end',
    'for i='..ranges[pick(#ranges)]..' do'}
  for j=1,pick(6)-1 do code[#code+1]=mov() end
  code[#code+1]=ops[pick(#ops)]
  for j=1,pick(8)-1 do code[#code+1]=mov() end
  code[#code+1]="end;return a,b,c,d,e,f"
  local f=assert(load(table.concat(code,';'),'=moves'))
  print(k,f())
end
