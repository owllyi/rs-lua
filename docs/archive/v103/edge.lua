-- Success/failure paths, call/return hooks, GC/re-entry and iterator semantics.
local checks=0
local function check(v) assert(v); checks=checks+1 end
for _,mode in ipairs{'incremental','generational'} do
  collectgarbage(mode)
  local aux=ipairs({})
  local watched={[aux]=true,[next]=true,[type]=true,[ipairs]=true,[rawlen]=true,[rawequal]=true,[rawget]=true,[rawset]=true,[select]=true}
  local calls,ret=0,0
  local function observer(event)
    local d=debug.getinfo(2,'f')
    if d and watched[d.func] then
      if event=='call' then calls=calls+1 elseif event=='return' then ret=ret+1 end
    end
  end
  for _,hook in ipairs{false,true} do
    if hook then debug.sethook(observer,'cr') end
    for i=1,32 do
      local marker={}
      local proxy=setmetatable({[1]=10},{
        __index=function(t,k) collectgarbage('step',1); if k==2 then return 12 elseif k==9 then error(marker) end end,
        __newindex=function() error(marker) end, __len=function() return 77 end,
        __eq=function() error(marker) end})
      local total=0
      for k,v in ipairs(proxy) do total=total+k+v end
      check(total==25 and rawlen(proxy)==1 and #proxy==77)
      check(rawget(proxy,2)==nil and rawset(proxy,3,'ok')==proxy and rawget(proxy,3)=='ok')
      local a,b=pcall(aux,proxy,8);check(not a and b==marker)
      check(type(proxy)=='table' and type(type)=='function' and type(nil)=='nil')
      check(not rawequal(proxy,{}) and rawequal(proxy,proxy))
      check(select('#',nil,1,nil)==3 and select(-2,nil,5,6)==5)
      check(select('#',next({}))==1 and select('#',aux({},0))==1)
      for _,fn in ipairs{type,ipairs,aux,next,rawlen,rawget,rawequal,rawset,select} do
        check(not pcall(fn))
      end
      check(not pcall(rawset,proxy,nil,3) and not pcall(rawset,proxy,0/0,3))
      check(not pcall(next,{},'missing') and not pcall(select,0,'bad'))
    end
    if hook then debug.sethook();check(calls>ret and ret>0);print(mode,calls,ret) end
  end
  local co=coroutine.create(function()
    local p=setmetatable({},{__pairs=function() coroutine.yield('pairs'); return next,{5},nil end})
    local s=0;for k,v in pairs(p) do s=s+k+v end;return s
  end)
  local ok,v=coroutine.resume(co);check(ok and v=='pairs')
  ok,v=coroutine.resume(co);check(ok and v==6)
  co=coroutine.create(function()
    local p=setmetatable({},{__index=function() coroutine.yield('invalid') end})
    local a,e=pcall(aux,p,0);return not a and e:match('yield')~=nil
  end)
  ok,v=coroutine.resume(co);check(ok and v and coroutine.status(co)=='dead')
end
print('OK',checks)
