-- Run as official 5.5.1 bytecode with a count hook on the host.
global assert,math,setmetatable
global opcode_result = 0
local function calculate(x,y)
  return {x+1,x+257,x-257,x*3,x%3,x^3,x/3,x//3,x&3,x|3,x~3,3<<x,x>>3,
          x+y,x-y,x*y,x%y,x^y,x/y,x//y,x&y,x|y,x~y,x<<y,x>>y,
          -x,~x,not x,#"abc",x..y}
end
local t=calculate(2,3)
assert(#t==30 and t[1]==3 and t[30]=="23")
local function add() return 9 end
local a=setmetatable({}, {__add=add})
assert(a+1==9 and a+257==9 and a+a==9)
local count=0
local function tick(t) count=count+1 return t end
local obj={go=tick}
local key={}
obj[key]="k"
obj[1]=4
obj.value=5
assert(obj:go()==obj and obj[key]=="k" and obj[1]==4 and obj.value==5)
local yes,no,real=true,false,1.0
local x,y
assert(x==nil and y==nil and math.type(real)=="float")
local mismatch=count==2
assert(yes and not no and not mismatch)
opcode_result=count
return opcode_result
