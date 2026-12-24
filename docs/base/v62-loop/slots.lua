-- A callback can change the next backedge even with no active hook.
local function run(slot, replacement, hooked)
  local out, edited = {}, false
  local function loop()
    for i=1,3 do
      out[#out+1]=i
      if not edited and not hooked then
        assert(debug.setlocal(1,slot,replacement))
        edited=true
      end
      if #out>5 then error('unexpected iteration count') end
    end
  end
  if hooked then
    debug.sethook(function()
      if not edited and debug.getinfo(2,'f').func==loop and #out==1 then
        debug.sethook()
        assert(debug.setlocal(2,slot,replacement))
        edited=true
      end
    end,'',1)
  end
  local ok,err=pcall(loop)
  debug.sethook()
  assert(edited)
  return ok,table.concat(out,','),err
end
for _,hooked in ipairs{false,true} do
  for slot,expected in ipairs{'1','1,3,5','1,8,9'} do
    local ok,values,err=run(slot,({0,2,7})[slot],hooked)
    assert(ok and values==expected,err or values)
    print(slot,hooked,values)
    if arg[1]=='guard' then
      local valid,_,reason=run(slot,false,hooked)
      assert(not valid and tostring(reason):find("invalid 'for' control",1,true))
      print(slot,hooked,reason)
    end
  end
end
