for _,mode in ipairs{'incremental','generational'} do
  collectgarbage(mode)
  for _,n in ipairs{0,1,3,7,16,31,257,1025,4095} do
    local t=table.create(n,1)
    for i=1,8192 do
      t[i]={i}
      if i%257==0 then collectgarbage('step',1) end
    end
    for i=2,8192 do t[i]=nil end
    for i=1,2048 do t['s'..i]=i end
    collectgarbage('collect')
    assert(t[1][1]==1 and #t==1)
    for i=2,8192 do t[i]=i end
    for i=2,8192 do assert(t[i]==i) end
    for i=1,2048 do assert(t['s'..i]==i) end
    assert(#t==8192)
  end
end
print('ok')
