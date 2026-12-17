#include "alloc.h"
#include <dlfcn.h>
#include <stdio.h>

static unsigned entered, caught;
static int marker;
static int pair(lua_State *L) {
  assert(lua_gettop(L)==1);
  lua_pushinteger(L, lua_tointeger(L, 1)+1);
  return 2;
}
static int fail(lua_State *L) {
  ++entered;
  lua_pushlightuserdata(L, &marker);
  return lua_error(L);
}
static int nested(lua_State *L) {
  assert(lua_checkstack(L, 10000)); /* always relocates on first call */
  lua_pushcfunction(L,fail);
  assert(lua_pcall(L,0,0,0)==LUA_ERRRUN);
  assert(lua_gettop(L)==1 && lua_touserdata(L,1)==&marker);
  ++caught;
  return lua_error(L);
}
static int unprotected(lua_State *L) {
  lua_pushcfunction(L,fail);
  lua_call(L,0,0);
  assert(0);
  return 0;
}
int main(void) {
  Ledger ledger={0};
  lua_State *L=lua_newstate(tracked_alloc,&ledger,17);
  assert(L);
  lua_pushinteger(L,1234);
  for (int i=0;i<100;i++) {
    lua_pushcfunction(L,pair);
    assert(lua_iscfunction(L, -1) && lua_tocfunction(L, -1)==pair);
    lua_pushinteger(L,41);
    assert(lua_pcall(L,1,LUA_MULTRET,0)==LUA_OK && lua_gettop(L)==3);
    assert(lua_tointeger(L,-2)==41 && lua_tointeger(L,-1)==42);
    lua_settop(L,1);
    lua_CFunction bad[]={fail,nested,unprotected};
    for (int j=0;j<3;++j) {
      lua_pushcfunction(L,bad[j]);
      assert(lua_pcall(L,0,2,0)==LUA_ERRRUN);
      assert(lua_gettop(L)==2 && lua_touserdata(L,-1)==&marker);
      lua_pop(L,1);
    }
    assert(lua_tointeger(L,1)==1234 && lua_gettop(L)==1);
    lua_pushcfunction(L,pair);
    lua_pushinteger(L,41);
    assert(lua_pcall(L,1,3,0)==LUA_OK && lua_isnil(L,-1));
    lua_settop(L,1);
  }
  assert(entered==300 && caught==100);
  void *h=dlopen("target/host/callback.so",RTLD_NOW | RTLD_LOCAL);
  if (!h) {fprintf(stderr,"%s\n",dlerror());return 1;}
  lua_CFunction plugin=(lua_CFunction)dlsym(h,"run_callback");
  assert(plugin);
  lua_pushcfunction(L,plugin);
  assert(lua_pcall(L,0,1,0)==LUA_ERRRUN && lua_tointeger(L,-1)==99);
  lua_settop(L,1);
  lua_pushcfunction(L,plugin);
  lua_pushinteger(L,40);
  assert(lua_pcall(L,1,1,0)==LUA_OK && lua_tointeger(L,-1)==42);
  lua_close(L);
  dlclose(h);
  assert(!ledger.live && !ledger.bytes);
  puts("E01/E02/E03 result counts, nested errors, stack movement, same C plugin OK");
}
