#include "alloc.h"
#include "lauxlib.h"
#include "lualib.h"
#include <stdio.h>

static void run(lua_State *L,const char *script) {
  int before=lua_gettop(L);
  int rc=luaL_loadstring(L,script);
  if(rc==LUA_OK) rc=lua_pcall(L,0,0,0);
  if(rc!=LUA_OK)fprintf(stderr,"status %d: %s\n%s\n",rc,lua_tostring(L,-1),script);
  assert(rc==LUA_OK && before==lua_gettop(L));
  lua_gc(L,LUA_GCCOLLECT);
}
int main(void){
  Ledger a={0};lua_State *L=lua_newstate(tracked_alloc,&a,70);assert(L);
  luaL_requiref(L,"_G",luaopen_base,1);lua_pop(L,1);
  luaL_requiref(L,"coroutine",luaopen_coroutine,1);lua_setglobal(L,"c");
  run(L,"local root,main=c.running(); assert(main and not c.isyieldable());"
      "local t; t=c.create(function(x,y) local co,b=c.running();"
      " assert(co==t and not b and c.isyieldable() and c.status(root)=='normal');"
      " assert(c.status(co)=='running'); local ok,msg=c.resume(t);assert(not ok);"
      " local r= c.yield(x,nil,y); return r+1 end);"
      "assert(c.status(t)=='suspended' and c.isyieldable(t));"
      "local ok,x,z,y=c.resume(t,9,10);assert(ok and x==9 and y==10 and z==nil);"
      "local yes,v=c.resume(t,41);assert(yes and v==42 and c.status(t)=='dead');"
      "local a,b=c.resume(t);assert(not a and type(b)=='string');assert(c.close(t))");
  run(L,"local token={};local closed=0;local t=c.create(function()"
      " local g <close> = setmetatable({},{__close=function(_,e)assert(e==token);closed=closed+1 end});"
      " c.yield(); error(token) end);"
      "assert(c.resume(t)); local ok,e=c.resume(t);assert(not ok and e==token);"
      "assert(c.status(t)=='dead' and closed==0);local a,b=c.close(t);"
      "assert(not a and b==token and closed==1);assert(c.close(t))");
  run(L,"local e={};local f=c.wrap(function(x) local a=c.yield(x+1,11);"
      " local g <close> = setmetatable({},{__close=function()error(e)end});error(1) end);"
      "local x,y=f(19);assert(x==20 and y==11);local ok,obj=pcall(f,1);assert(not ok and obj==e)");
  run(L,"local f=c.wrap(function() local ok,v=pcall(function()return c.yield(17)end);"
      " assert(ok and v==55);local n=0;"
      " local status,e=xpcall(function() c.yield(18);error(41) end,function(x)n=n+1;return x+1 end);"
      " assert(not status and e==42 and n==1);return 70 end);"
      "assert(f()==17);collectgarbage();assert(f(55)==18);assert(f()==70)");
  run(L,"local a=false;local t=c.create(function()"
      " local z <close> = setmetatable({},{__close=function()a=true end});"
      " c.close();error('unreachable') end);"
      "local ok,v=c.resume(t);assert(ok and not v and a);assert(c.status(t)=='dead');"
      "assert(not pcall(c.close));assert(not pcall(c.create,{}));assert(not pcall(c.status,1))");
  run(L,"local function many(...)return select('#',...),... end;"
      "local t=c.create(function()return c.yield(1,2,3,4) end);"
      "local n= many(c.resume(t));assert(n==5);"
      "local a,b,x,y=many(c.resume(t,nil,2));assert(a==3 and b and x==nil and y==2)");
  run(L,"local n=0;local t;t=c.create(function()"
      " local a <close> = setmetatable({},{__close=function(_,e) assert(e==nil);n=n+10 end});"
      " local b <close> = setmetatable({},{__close=function()"
      "   n=n+1;pcall(c.close,t);n=999 end});c.yield(7) end);"
      "local ok,v=c.resume(t);assert(ok and v==7);assert(c.close(t));"
      "assert(n==11 and c.status(t)=='dead');assert(c.close(t))");
  run(L,"local f=c.wrap(function() local t=setmetatable({},"
      "{__pairs=function(o) return c.yield(21) end});"
      "local a,b,c,d=pairs(t);assert(a==1 and b==2 and c==nil and d==4);"
      "return dofile('tests/lua/y-file.lua') end);"
      "assert(f()==21);assert(f(1,2,nil,4,5)==24);"
      "local a,b,c=f(99);assert(a==99 and b==nil and c==42)");
  run(L,"local n=0;local function f()"
      " local a <close> = setmetatable({},{__close=function(_,e)"
      "   assert(e==21);n=n+10;error(22) end});"
      " local b <close> = setmetatable({},{__close=function()n=n+1;error(21) end});"
      " c.yield(8);return 9 end;"
      "local t=c.create(f);assert(c.resume(t));local ok,e=c.resume(t);"
      "assert(not ok and e==21 and n==1);ok,e=c.close(t);"
      "assert(not ok and e==22 and n==11);"
      "local w=c.wrap(f);assert(w()==8);ok,e=pcall(w);"
      "assert(not ok and e==22 and n==22)");
  lua_close(L);assert(!a.live&&!a.bytes);
  puts("coroutine library: status, wrap, self-close, errors and yielding pcall/xpcall OK");
}
