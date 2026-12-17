#include "alloc.h"
#include "lauxlib.h"
#include <stdio.h>
static int calls,closed;
static int handler(lua_State *L){
  assert(lua_gettop(L)==1 && lua_checkstack(L,1000));
  lua_gc(L,LUA_GCCOLLECT);
  ++calls;
  if(lua_isnil(L,1))lua_pushinteger(L,11);
  else {
    assert(lua_isinteger(L,1));
    lua_pushinteger(L,lua_tointeger(L,1)+1);
  }
  return 1;
}
static int close_guard(lua_State *L){
  assert(lua_gettop(L)==2 && lua_isinteger(L,2));
  assert(lua_tointeger(L,2)==11 && calls==1);
  closed++;
  lua_pushinteger(L,20);return lua_error(L);
}
static int fail(lua_State *L){return lua_error(L);}
static int unprotected(lua_State *L){
  lua_pushcfunction(L,fail);lua_pushnil(L);lua_call(L,1,0);
  abort();
}
static int protected(lua_State *L){
  lua_pushcfunction(L,fail);lua_pushinteger(L,40);
  assert(lua_pcall(L,1,0,0)==LUA_ERRRUN && lua_tointeger(L,-1)==40);
  assert(!calls);return lua_error(L);
}
static void run(lua_State *L,lua_CFunction f,int result) {
  calls=0;
  lua_settop(L,1);lua_pushcfunction(L,f);
  assert(lua_pcall(L,0,LUA_MULTRET,-2)==LUA_ERRRUN);
  assert(lua_gettop(L)==2 && lua_tointeger(L,2)==result && calls==1);
}
int main(void) {
  Ledger mem={0};
  lua_State *L=lua_newstate(tracked_alloc,&mem,1);assert(L);
  lua_pushcfunction(L,handler);
  run(L,protected,41);
  run(L,unprotected,11);
  lua_settop(L,1);
  lua_register(L,"raise",fail);
  lua_newtable(L);lua_newtable(L);
  lua_pushcfunction(L,close_guard);lua_setfield(L,3,"__close");
  lua_setmetatable(L,2);lua_setglobal(L,"guard");
  calls=0;
  assert(!luaL_loadstring(L,"local g <close> = guard; raise(10)"));
  assert(lua_pcall(L,0,0,1)==LUA_ERRRUN);
  assert(lua_gettop(L)==2 && calls==2 && closed==1 && lua_tointeger(L,2)==21);
  lua_close(L);assert(!mem.live && !mem.bytes);
  puts("Y03 handler before close, replacement errors and inherited handler OK");
}
