#include "alloc.h"
#include "lauxlib.h"
#include <stdio.h>

static int setmt(lua_State *L) {lua_setmetatable(L,1);return 1;}
static int seen;
static int concat(lua_State *L) {
  assert(lua_gettop(L)==2 && lua_checkstack(L,600));
  lua_gc(L,LUA_GCCOLLECT);
  seen++;
  if(lua_istable(L,1)){
    if(lua_type(L,2)==LUA_TNUMBER)lua_pushliteral(L,"left-number");
    else {assert(!strcmp(lua_tostring(L,2),"3x"));lua_pushliteral(L,"left-string");}
  } else {
    assert(lua_istable(L,2) && lua_isinteger(L,1));
    lua_pushliteral(L,"right-number");
  }
  return 1;
}
static int call(lua_State *L) {
  assert(lua_gettop(L)==3 && lua_istable(L,1));
  assert(lua_checkstack(L,1200));
  lua_gc(L,LUA_GCCOLLECT);
  lua_pushinteger(L,lua_tointeger(L,2)+lua_tointeger(L,3));
  lua_pushvalue(L,1);return 2;
}
static int fail(lua_State *L){lua_pushvalue(L,1);return lua_error(L);}
static void run(lua_State *L,const char *src,int n){
  lua_settop(L,0);lua_gc(L,LUA_GCCOLLECT);
  assert(luaL_loadstring(L,src)==0);
  int rc=lua_pcall(L,0,LUA_MULTRET,0);
  if(rc)fprintf(stderr,"rc=%d %s\n",rc,lua_tostring(L,-1));
  assert(!rc && lua_gettop(L)==n);
}
static void chain(lua_State *L,int n,int tail) {
  char text[512];
  snprintf(text,sizeof(text),
    "local a=function(...)return 42 end;"
    "for i=1,%d do a=setmt({},{__call=a}) end; %s",n,
    tail?"return a()":"local x=a();return x");
  lua_settop(L,0);lua_gc(L,LUA_GCCOLLECT);assert(!luaL_loadstring(L,text));
  int rc=lua_pcall(L,0,1,0);
  if(n<=15)assert(!rc && lua_tointeger(L,-1)==42);
  else assert(rc==LUA_ERRRUN && strstr(lua_tostring(L,-1),"chain too long"));
}
int main(void){
  Ledger mem={0};lua_State *L=lua_newstate(tracked_alloc,&mem,70);assert(L);
  lua_register(L,"setmt",setmt);
  lua_newtable(L);lua_newtable(L);
  lua_pushcfunction(L,call);lua_setfield(L,-2,"__call");
  lua_pushcfunction(L,concat);lua_setfield(L,-2,"__concat");
  lua_setmetatable(L,1);lua_setglobal(L,"obj");
  lua_getglobal(L,"obj");lua_pushinteger(L,40);lua_pushinteger(L,2);
  assert(!lua_pcall(L,2,LUA_MULTRET,0) && lua_gettop(L)==2 && lua_tointeger(L,1)==42);
  lua_getglobal(L,"obj");assert(lua_rawequal(L,2,3));lua_settop(L,0);lua_gc(L,LUA_GCCOLLECT);
  run(L,"return obj(31,11)",2);assert(lua_tointeger(L,1)==42);
  run(L,"local a,b=obj(1,2);return a,b==obj",2);assert(lua_tointeger(L,1)==3 && lua_toboolean(L,2));
  run(L,"local t=setmt({x=4},{__call=function(me,...)return me.x,... end});"
        "local w=setmt({y=2},{__call=t});local x,y,z=w(3);return x*10+y.y,z",2);
  assert(lua_tointeger(L,1)==42 && lua_tointeger(L,2)==3);
  run(L,"local t={};setmt(t,{__call=function(self,n)if n==0 then return 42 end;"
        "return self(n-1) end});return t(50000)",1);assert(lua_tointeger(L,1)==42);
  for(int n=14;n<=16;n++){chain(L,n,0);chain(L,n,1);}
  run(L,"return obj..3, 2 ..obj, 'x'..obj..3 ..'x'",3);
  assert(!strcmp(lua_tostring(L,1),"left-number"));
  assert(!strcmp(lua_tostring(L,2),"right-number"));
  assert(!strcmp(lua_tostring(L,3),"xleft-string") && seen==3);
  lua_settop(L,0);lua_gc(L,LUA_GCCOLLECT);lua_getglobal(L,"obj");lua_pushinteger(L,7);lua_concat(L,2);
  assert(!strcmp(lua_tostring(L,1),"left-number") && seen==4);
  run(L,"local m={};m.__concat=function(a,b)return setmt({v=a.v*10+b.v},m) end;"
        "local function t(v)return setmt({v=v},m) end;"
        "return (t(1)..t(2)..t(3)).v",1);assert(lua_tointeger(L,1)==33);
  run(L,"local m=setmt({},{__call=function(_,x,y)return 42 end});"
        "local a=setmt({},{__add=m});return a+3",1);assert(lua_tointeger(L,1)==42);
  lua_settop(L,0);lua_gc(L,LUA_GCCOLLECT);
  lua_getglobal(L,"obj");assert(lua_getmetatable(L,1));
  lua_pushcfunction(L,fail);lua_setfield(L,2,"__call");lua_pop(L,1);
  lua_pushvalue(L,1);assert(lua_pcall(L,0,1,0)==LUA_ERRRUN && lua_rawequal(L,1,-1));
  lua_close(L);assert(!mem.live && !mem.bytes);
  puts("TM04 chained calls, tail reuse, original concat operands and right folds OK");
}
