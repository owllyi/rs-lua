local function seq(a,b,d)
  local out={}
  for i=a,b,d do
    assert(#out<25)
    out[#out+1]=string.pack("d",i)
  end
  return table.concat(out)
end
for _,d in ipairs{1.0,-1.0,0.5,-0.5,0.1,-0.1} do
  for _,b in ipairs{-1.0,0.0,1.0} do
    local s=seq(0.0,b,d)
    print((s:gsub(".",function(c) return string.format("%02x",string.byte(c)) end)))
  end
end
assert(not pcall(seq,0.0,2.0,0.0))
local co=coroutine.create(function()
  for i=2.0,0.0,-0.5 do coroutine.yield(i) end
end)
for j=4,0,-1 do
  local ok,x=coroutine.resume(co)
  assert(ok and x==j/2)
end
assert(coroutine.resume(co))
-- Change all three floating control slots without changing the type.
local function change(slot)
  local s={}
  for i=1.0,3.0 do
    s[#s+1]=i
    if #s==1 then assert(debug.setlocal(1,slot+2,({1.0,2.0,7.0})[slot])) end
    assert(#s<6)
  end
  print(slot,table.concat(s,","))
end
for j=1,3 do change(j) end
