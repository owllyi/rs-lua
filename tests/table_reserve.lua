-- Initial reservation must not affect migration during subsequent growth.
for _,mode in ipairs{"incremental","generational"} do
  collectgarbage(mode)
  for _,array in ipairs{0,1,2,7,16} do
    for _,hash in ipairs{0,1,3,8,31,128} do
      local t = table.create(array,hash)
      assert(next(t) == nil)
      local owner = {}
      t.owner = owner
      for i=128,1,-1 do
        t[i] = {i}
        if i%8 == 0 then collectgarbage("step",1) end
      end
      for i=2,128,2 do t[i] = nil end
      for i=129,400 do t[i] = {i} end
      collectgarbage("collect")
      local count = 0
      for k,v in pairs(t) do
        if k == "owner" then assert(v == owner)
        else assert((k>128 or k%2 == 1) and v[1] == k) end
        count = count+1
      end
      assert(count == 337 and t.owner == owner)
    end
  end
end
print("table reservation OK")
