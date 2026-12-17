local num = tonumber
local function check(x, expected, kind)
  local a,b = num(x)
  assert(a == expected and b == nil and math.type(a) == kind)
end
check("  +00042\n",42,"integer")
check("-999999999999999999",-999999999999999999,"integer")
check("9223372036854775807",math.maxinteger,"integer")
check("-9223372036854775808",math.mininteger,"integer")
check("9223372036854775808",2.0^63,"float")
check("000000000000000000000001",1,"integer")
check("0xffffffffffffffff",-1,"integer")
check("-0.75e2",-75,"float")
check("42\0",nil,nil)
check("",nil,nil)
check({},nil,nil)
check(false,nil,nil)
check(3.0,3,"float")
assert(not pcall(num))
assert(num("12",8)==10 and num("12",nil)==12)
local count=0
debug.sethook(function(event)
  if event=="call" and debug.getinfo(2,"f").func==num then count=count+1 end
end,"c")
local value=num("123")
debug.sethook()
assert(value==123 and count==1)
print("numeric calls OK")
for _,f in ipairs{math.floor,math.ceil} do
  for _,x in ipairs{math.mininteger,math.maxinteger,0,1.5,-1.5,0.0,-0.0,
                     math.huge,-math.huge,2.0^63,-2.0^63,0/0,"3.25"} do
    local a,b = f(x)
    local ref = f(x,true)
    assert((a==ref or (a~=a and ref~=ref)) and math.type(a)==math.type(ref) and b==nil)
    print(math.type(a),a==a and a or "nan")
  end
  assert(not pcall(f) and not pcall(f,{}))
end
