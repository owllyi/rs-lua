local count=assert(package.loadlib(arg[1],"count_alloc"))
for _,n in ipairs{1,2,3,4,8,9,16,17,64,65,256} do
  for _,step in ipairs{1,2,3,4,16} do
    local function fill()
      local t={}
      for i=1,n do t[i*step]=i end
      for i=1,n do assert(t[i*step]==i) end
    end
    fill()
    collectgarbage("collect")
    collectgarbage("stop")
    local a,b,c,d=count(fill)
    collectgarbage("restart")
    print(n,step,a,b,c,d)
  end
end
