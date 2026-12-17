local mode = assert(arg[1])
collectgarbage(mode)
for round = 1, 100 do
  collectgarbage("stop")
  local weak = setmetatable({}, {__mode="v"})
  local saved, count = nil, 0
  do
    local u = T.newuserdata(0, 1)
    debug.setuservalue(u, {owner=u, id=round})
    debug.setmetatable(u, {__gc=function(obj)
      count = count + 1
      saved = obj
    end})
    weak[1] = u
  end
  collectgarbage()
  assert(count == 1 and saved and weak[1] == nil)
  collectgarbage()
  assert(debug.getuservalue(saved).owner == saved)
  assert(debug.getuservalue(saved).id == round)
  weak[1], saved = saved, nil
  collectgarbage()
  collectgarbage()
  assert(count == 1 and weak[1] == nil)
  collectgarbage("restart")
end

-- An ephemeron can expose an opaque userdata used as an earlier weak
-- key. No gray node is queued if the userdata has no metatable.
for reverse=0,1 do
  for round=1,24 do
    collectgarbage("stop")
    local rows={}
    local first=T.newuserdata(0,0)
    local prev=first
    for i=1,32 do
      local nextkey=T.newuserdata(0,0)
      rows[reverse==0 and i or 33-i]=setmetatable({[prev]=nextkey},{__mode="k"})
      prev=nextkey
    end
    local last=setmetatable({[prev]={round}},{__mode='k'})
    prev=nil
    collectgarbage()
    for i=1,32 do
      first=assert(rows[reverse==0 and i or 33-i][first])
    end
    assert(last[first][1]==round)
    first=nil
    collectgarbage(); collectgarbage()
    assert(next(last)==nil)
    for i=1,32 do assert(next(rows[i])==nil) end
    collectgarbage("restart")
  end
end
-- A survival-age owner may acquire a fresh metatable just before promotion.
-- The table is the sole route to both the child and the finalizer.
for round=1,64 do
  collectgarbage("stop")
  local saved,count=nil,0
  local function finish(obj)
    count=count+1
    saved=obj
    assert(debug.getmetatable(obj).v[1]==round)
  end
  collectgarbage()
  local owner=T.newuserdata(0,0)
  collectgarbage("step")
  debug.setmetatable(owner,{v={round}, __gc=finish})
  for _=1,5 do
    collectgarbage("step")
    assert(debug.getmetatable(owner).v[1]==round)
  end
  owner=nil
  collectgarbage()
  assert(count==1 and saved and debug.getmetatable(saved).v[1]==round)
  collectgarbage()
  debug.setmetatable(saved,{v={round}, __gc=finish})
  saved=nil
  collectgarbage()
  assert(count==2 and saved)
  saved=nil
  collectgarbage();collectgarbage()
  assert(count==2)
  collectgarbage("restart")
end
