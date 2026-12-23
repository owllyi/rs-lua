/* The caller of lua_resume can be NULL even in a nested host callback. */
#include "lauxlib.h"
#include <assert.h>
#include <stdio.h>

static lua_State *parent;
static int visit(lua_State *L) {
  assert(lua_gettop(parent) == 2);
  assert(lua_checkstack(parent, 8192));
  lua_pushinteger(parent, 42);
  lua_copy(parent, -1, 1);
  lua_settop(parent, 2);
  lua_gc(L, LUA_GCCOLLECT);
  return luaL_error(L, "nested error");
}

static int outer(lua_State *L) {
  lua_State *child = lua_newthread(L);
  int count;
  lua_pushcfunction(child, visit);
  assert(lua_resume(child, NULL, 0, &count) == LUA_ERRRUN);
  assert(lua_tointeger(L, 1) == 42);
  lua_settop(L, 1);
  return 1;
}

int main(void) {
  parent = luaL_newstate();
  assert(parent);
  for (int i = 0; i < 12; ++i) {
    lua_pushcfunction(parent, outer);
    lua_pushinteger(parent, i);
    assert(lua_pcall(parent, 1, 1, 0) == LUA_OK);
    assert(lua_tointeger(parent, -1) == 42);
    lua_pop(parent, 1);
    lua_gc(parent, LUA_GCCOLLECT);
  }
  lua_close(parent);
  puts("ancestor ok");
}
