local n=0
local function check(expr) assert(expr); n=n+1 end
local co=coroutine.create(function() end)
check(select('#',debug.gethook())==1 and debug.gethook()==nil and debug.gethook(co)==nil)
local function hook()end
debug.sethook(hook,'c',10)
local h,m,k=debug.gethook()
debug.sethook()
check(h==hook and m=='c' and k==10 and debug.gethook()==nil)
debug.sethook(co,hook,'r',0)
check(debug.gethook()==nil and debug.gethook(co)==hook)
debug.sethook(co)
for _,key in ipairs{'', 'probe',('a'):rep(32),('b'):rep(33),('c'):rep(200)} do
  package.loaded[key]=false
  local installed={}
  package.preload[key]=function(name)
    collectgarbage('collect')
    check(key==name)
    return installed
  end
  check(select('#',require(key))==2)
  check(select('#',require(key))==1 and require(key)==installed)
  package.loaded[key]=nil
  package.preload[key]=nil
end
package.loaded.probe=77
check(require('probe\0ignore')==77)
package.loaded['1234']=123
check(require(1234)==123)
package.preload.audit_o=function() package.loaded.audit_o=33;require('probe') end
check(require('audit_o')==33 and require('audit_o')==33)
for _,mode in ipairs{'incremental','generational'} do
  collectgarbage(mode)
  local b=table.create(129)
  collectgarbage('collect')
  for run=1,100 do
    local a=table.create(128)
    for j=1,128 do if j%4~=0 then a[j]={run,j} end end
    check(table.move(a,1,128,2,b)==b)
    a=nil
    collectgarbage('step',128)
    for j=1,128 do
      local v=b[j+1]
      check((j%4==0 and v==nil) or (v[1]==run and v[2]==j))
    end
  end
  local a={1,2,3,4}
  table.move(a,1,3,2,a);check(table.concat(a)== '1123')
  table.move(a,2,4,1,a);check(table.concat(a)== '1233')
  local log={}
  local u=setmetatable(table.create(10),{__index=function(_,k)log[#log+1]='g'..k;return k end})
  local v=setmetatable(table.create(20),{__newindex=function(_,k,w)log[#log+1]='s'..k..w end})
  table.move(u,1,3,1,v);check(table.concat(log,' ')=='g1 s11 g2 s22 g3 s33')
  check(not pcall(table.move,a,1,2,math.maxinteger,b))
  local t={}
  table.move({[-5]=7,[-4]=9},-5,-4,0,t);check(t[0]==7 and t[1]==9)
end
print('OK',n)
