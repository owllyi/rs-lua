local bytes={}
for i=0,255 do bytes[#bytes+1]=string.char(i) end
local str=table.concat(bytes)
local function test()
  local out={}
  for _,i in ipairs{math.mininteger,-257,-256,-23,-9,-1,0,1,2,250,256,257,math.maxinteger,"3",4.0} do
    local one,extra=str:byte(i)
    local ref=string.byte(str,i,i)
    assert(one==ref and extra==nil)
    for _,j in ipairs{-257,-255,-1,0,1,4,20,21,22,255,256,257,math.maxinteger} do
      local a,b,c,d,e=str:byte(i,j)
      local x=string.byte(str,i,j)
      assert(x==a)
      out[#out+1]=table.concat({tostring(a),tostring(b),tostring(c),tostring(d),tostring(e)},',')
    end
  end
  local y,z=str:byte(nil,nil)
  assert(y==0 and z==nil)
  assert(string.byte(123,2)==50)
  assert(not pcall(function() local a=str:byte({}) end))
  return table.concat(out,';')
end
local fast=test()
local calls=0
debug.sethook(function() if debug.getinfo(2,'f').func==string.byte then calls=calls+1 end end,'c')
local slow=test()
debug.sethook()
assert(fast==slow and calls>390)
print(fast)
