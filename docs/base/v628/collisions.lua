for _,mode in ipairs{'incremental','generational'} do
  collectgarbage(mode)
  local t=table.create(0,128)
  local keys={0,math.mininteger,math.maxinteger,'a','e','i','m'}
  for j=1,80 do keys[#keys+1]=127*j end
  for r=1,80 do
    for j,k in ipairs(keys) do t[k]={j,r} end
    for j,k in ipairs(keys) do
      assert(t[k][1]==j and t[k][2]==r)
      if j%3==r%3 then t[k]=nil end
    end
    collectgarbage('step',10)
    local n=0
    for k,v in pairs(t) do
      n=n+1
      assert(keys[v[1]]==k and v[2]==r and v[1]%3~=r%3)
    end
    assert(n==58)
  end
end
print('ok')
