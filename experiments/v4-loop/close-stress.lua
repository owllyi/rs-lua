local function f(n)
  if n==0 then return 42 end
  local r=f(n-1)
  return r+1
end
for i=1,20 do
  local co=coroutine.create(function()
    local v=12
    local function a() return v end
    local guard <close> = setmetatable({}, { __close=function()
        assert(a()==12)
        coroutine.yield(a)
        assert(f(1024)==1066)
    end })
    return table.unpack((function() local t={} for j=1,1000 do t[j]=j end return t end)())
  end)
  local ok,a=coroutine.resume(co)
  assert(ok and a()==12)
  collectgarbage()
  local t=table.pack(coroutine.resume(co))
  assert(t.n==1001 and t[1] and t[1001]==1000)
  for j=1,1000 do assert(t[j+1]==j) end
end
print('ok')
