-- Check both operand orders, negative strides and wrapping sums.
local function run(first,last,step,seed)
  local x=seed
  for i=first,last,step do x=x+i end
  local y=seed
  for i=first,last,step do y=i+y end
  assert(x==y)
  return x
end
for _,n in ipairs{0,1,32,33,34,1023,1024,1025,4097} do
  for _,step in ipairs{-7,-1,1,3} do
    local first=step>0 and math.maxinteger-40000 or math.mininteger+40000
    local last=first+(n-1)*step
    local v=run(first,last,step,math.maxinteger)
    debug.sethook(function() end,'',1)
    local reference=run(first,last,step,math.maxinteger)
    debug.sethook()
    assert(v==reference)
    print(n,step,v)
  end
end
