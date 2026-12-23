for _,mode in ipairs{"incremental","generational"} do
  collectgarbage(mode)
  local function run()
    local parent=coroutine.running()
    local target=11
    local child=coroutine.create(function()
      local grand=coroutine.create(function()
        assert(coroutine.status(parent)=="normal")
        assert(debug.traceback(parent):match("stack traceback"))
        collectgarbage("collect")
        for level=0,12 do
          if not debug.getinfo(parent,level,"f") then break end
          for i=1,30 do
            local key,value=debug.getlocal(parent,level,i)
            if not key then break end
            if key=="target" and value==11 then
              assert(debug.setlocal(parent,level,i,19)=="target")
              return true
            end
          end
        end
      end)
      local ok,r=coroutine.resume(grand)
      assert(ok and r)
      return true
    end)
    collectgarbage("stop")
    do local g=setmetatable({},{__gc=function()
      local ok,r=coroutine.resume(child)
      assert(ok and r)
    end}) end
    collectgarbage("collect")
    assert(target==19)
    collectgarbage("restart")
  end
  run()
  assert(coroutine.resume(coroutine.create(run)))
end
