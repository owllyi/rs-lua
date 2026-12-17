#include "alloc.h"
#include "lauxlib.h"
#include <stdio.h>
static int gets, sets;
static int read_key(lua_State *L) {
  assert(lua_gettop(L)==2 && lua_istable(L,1));
  assert(lua_checkstack(L,450));lua_gc(L,LUA_GCCOLLECT);
  gets++;
  if(lua_isinteger(L,2)) lua_pushinteger(L,lua_tointeger(L,2)+40);
  else if(!strcmp(lua_tostring(L,2),"raise")){
    lua_pushvalue(L,1);return lua_error(L);
  }
  else {lua_pushvalue(L,2);}
  return 1;
}
static int write_key(lua_State *L) {
  assert(lua_gettop(L)==3 && lua_istable(L,1));
  assert(lua_checkstack(L,1024));lua_gc(L,LUA_GCCOLLECT);
  sets++;
  lua_pushvalue(L,2);lua_pushinteger(L,lua_tointeger(L,3)+1);
  lua_rawset(L,1);
  return 0;
}
static int throws(lua_State *L) {
  lua_getfield(L,1,"raise");return 1;
}
static int setmt(lua_State *L) {
  assert(lua_gettop(L)==2);lua_setmetatable(L,1);return 1;
}
static void run(lua_State *L,const char *src,int n) {
  int top=lua_gettop(L);
  assert(luaL_loadstring(L,src)==LUA_OK);
  int rc=lua_pcall(L,0,n,0);
  if(rc!=LUA_OK) fprintf(stderr,"execution failed %d: %s\n",rc,lua_tostring(L,-1));
  assert(rc==LUA_OK && lua_gettop(L)==top+n);
}
static void loop(lua_State *L,const char *src) {
  assert(luaL_loadstring(L,src)==LUA_OK);
  assert(lua_pcall(L,0,1,0)==LUA_ERRRUN);
  assert(strstr(lua_tostring(L,-1),"chain too long"));
  lua_pop(L,1);
}
int main(void) {
  Ledger mem={0};
  lua_State *L=lua_newstate(tracked_alloc,&mem,7);assert(L);
  lua_register(L,"setmt",setmt);
  lua_newtable(L);lua_newtable(L);
  lua_pushcfunction(L,read_key);lua_setfield(L,-2,"__index");
  lua_pushcfunction(L,write_key);lua_setfield(L,-2,"__newindex");
  lua_setmetatable(L,-2);
  lua_pushvalue(L,1);lua_setglobal(L,"t");
  assert(lua_getglobal(L,"t")==LUA_TTABLE && lua_rawequal(L,-1,1));lua_pop(L,1);
  lua_pushstring(L,"test");assert(lua_gettable(L,-2)==LUA_TSTRING);
  assert(!strcmp(lua_tostring(L,-1),"test"));lua_pop(L,1);
  assert(lua_geti(L,-1,2)==LUA_TNUMBER && lua_tointeger(L,-1)==42);lua_pop(L,1);
  lua_pushinteger(L,41);lua_seti(L,-2,2);
  assert(lua_rawgeti(L,1,2)==LUA_TNUMBER && lua_tointeger(L,-1)==42);lua_pop(L,1);
  lua_pushstring(L,"x");lua_pushinteger(L,1);lua_settable(L,-3);
  lua_pushinteger(L,12);lua_setfield(L,1,"x");
  lua_pushstring(L,"y");assert(lua_rawget(L,1)==LUA_TNIL);lua_pop(L,1);
  assert(gets==2 && sets==2 && lua_gettop(L)==1);
  run(L,"t[3]=20; t.y=8; local k=4; return t[2]+t[3]+t.x+t.y+t[k],t.name",2);
  assert(lua_tointeger(L,-2)==128 && !strcmp(lua_tostring(L,-1),"name"));lua_pop(L,2);
  assert(gets==4 && sets==4);
  /* Occupied array slots bypass __newindex, including a false value.
   * Deleting the tail shrinks the array. The next write invokes __newindex. */
  run(L,"local n=0;local v=setmt({1,false,3},{__newindex=function()n=n+1 end});"
        "local k=2;v[k]={7};v[3]=nil;v[3]=99;return n,#v,v[k][1]",3);
  assert(lua_tointeger(L,-3)==1 && lua_tointeger(L,-2)==2 && lua_tointeger(L,-1)==7);
  lua_pop(L,3);
  lua_pushcfunction(L,throws);lua_pushvalue(L,1);
  assert(lua_pcall(L,1,1,0)==LUA_ERRRUN && lua_rawequal(L,1,-1));lua_pop(L,1);
  assert(luaL_loadstring(L,"return t.raise")==0);
  assert(lua_pcall(L,0,1,0)==LUA_ERRRUN && lua_rawequal(L,1,-1));lua_pop(L,1);
  run(L,"local a={};local b=setmt({}, {__index=a,__newindex=a});"
        "local c=setmt({}, {__index=b,__newindex=b});c.x=42;return a.x+b.x+c.x",1);
  assert(lua_tointeger(L,-1)==126);lua_pop(L,1);
  run(L,"local n=0;local mt={__index=function(s,k)return n+k end,"
        "__newindex=function(s,k,v)n=n+v end};return setmt({},mt)",1);
  lua_pushinteger(L,40);lua_setfield(L,-2,"v");
  lua_geti(L,-1,2);assert(lua_tointeger(L,-1)==42);lua_pop(L,2);
  run(L,"local a={};local mt={};setmt(a,mt);local y=a.x;"
        "mt.__index={x=8};local z=a.x;mt.__index=nil;return y,z,a.x",3);
  assert(lua_isnil(L,-3)&&lua_tointeger(L,-2)==8&&lua_isnil(L,-1));lua_pop(L,3);
  run(L,"local methods={f=function(s,n)return s.x+n end};"
        "return setmt({x=40},{__index=methods}):f(2)",1);
  assert(lua_tointeger(L,-1)==42);lua_pop(L,1);
  run(L,"setmt(1,{__index={x=42}});return (3.5).x",1);
  assert(lua_tointeger(L,-1)==42);lua_pop(L,1);
  loop(L,"local t={};setmt(t,{__index=t});return t.x");
  loop(L,"local t={};setmt(t,{__newindex=t});t.x=1");
  assert(lua_gettop(L)==1);
  lua_close(L);assert(!mem.live && !mem.bytes);
  puts("TM02 Lua and API indexing, chains, raw access, GC, errors and relocation OK");
}
