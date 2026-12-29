local values={-math.huge,math.mininteger, -0x1p63, math.mininteger+1,-9007199254740993,-0x1p53,-9007199254740991,-1.25,-1,-0.0,0,0.0,1,1.25,9007199254740991,0x1p53,9007199254740993,math.maxinteger,0x1p63,math.huge,0/0}
local function val(x)
  if x~=x then return 'nan' end
  return math.type(x)=='integer' and ('i'..x) or string.format('%a',x)
end
for _,a in ipairs(values) do for _,b in ipairs(values) do
  print(val(math.min(a,b)),val(math.max(a,b)),val(math.min(a,b,0)),val(math.max(a,b,0)))
end end
