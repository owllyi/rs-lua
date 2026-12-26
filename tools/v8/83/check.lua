local function check()
  local vals={false,1,1.25,'a',{},print,coroutine.create(print),io.stdout}
  local expect={'boolean','number','number','string','table','function','thread','userdata'}
  for _,mode in ipairs{'generational','incremental'} do
    collectgarbage(mode)
    for i=1,5000 do
      local k=i%8+1
      assert(type(vals[k])==expect[k] and type(nil)=='nil')
      if i%51==0 then collectgarbage('collect') end
      assert(type('x'..i)=='string')
    end
  end
  assert(not pcall(type))
  print('ok')
end
check()
