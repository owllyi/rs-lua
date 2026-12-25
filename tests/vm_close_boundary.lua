-- A failed normal close unwinds the abandoned frame before the next
-- method runs. The next error object must also survive GC and suspension.
local function check(scope, pause, replace)
  local log={}
  local first,second={},{}
  local function close(self,err)
    local id=self.id
    log[#log+1]=id
    if pause then
      assert(coroutine.yield(id)==id)
    end
    collectgarbage("collect")
    local caller=debug.getinfo(2,"S")
    if id==3 then
      assert(caller.what=="Lua" and err==nil)
      error(first,0)
    end
    assert(caller.what=="C")
    if id==2 then
      assert(err==first)
      if replace then error(second,0) end
    else
      assert(id==1 and err==(replace and second or first))
    end
  end
  local function new(id) return setmetatable({id=id},{__close=close}) end
  local function run()
    local a <close> = new(1)
    local b <close> = new(2)
    do
      local c <close> = new(3)
      if not scope then return 41,42 end
    end
    error("unreachable")
  end
  local resume=coroutine.wrap(function()
    local ok,e=pcall(run)
    assert(not ok and e==(replace and second or first))
    return "done", 23
  end)
  local reply
  if pause then
    for id=3,1,-1 do
      assert(resume(reply)==id)
      collectgarbage("collect")
      reply=id
    end
  end
  local result,value=resume(reply)
  assert(result=="done" and value==23 and table.concat(log)=="321")
end
for _,mode in ipairs{"incremental","generational"} do
  collectgarbage(mode)
  for mask=0,7 do check(mask&1~=0,mask&2~=0,mask&4~=0) end
end
