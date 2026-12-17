/* Exercise the same values as stack slots, closure captures and values
 * transferred to another thread. Only public Lua 5.5 APIs are used. */
#include "lua.h"
#include "lauxlib.h"
#include <assert.h>
#include <stdio.h>

static int token;

static int identity(lua_State *L) {
  return lua_gettop(L);
}

static int inspect(lua_State *L) {
  assert(lua_gettop(L) == 0);
  assert(lua_checkstack(L, 256));
  assert(lua_type(L, 1) == LUA_TNONE && !lua_rawequal(L, 1, 1));
  assert(lua_type(L, LUA_REGISTRYINDEX) == LUA_TTABLE);
  for (int i = 1; i <= 7; ++i) {
    int key = lua_upvalueindex(i);
    lua_pushvalue(L, key);
    assert(lua_rawequal(L, key, -1) && lua_rawequal(L, i, key));
    assert(lua_type(L, i) == lua_type(L, key));
  }
  assert(lua_isnil(L, 1) && !lua_toboolean(L, 1));
  assert(lua_isboolean(L, 2) && !lua_toboolean(L, 2));
  assert(lua_isinteger(L, 3) && lua_toboolean(L, 3));
  assert(lua_isstring(L, 3) && lua_tointegerx(L, 3, NULL) == 0);
  assert(!lua_isinteger(L, 4) && lua_tonumberx(L, 4, NULL) == 0.5);
  assert(lua_islightuserdata(L, 5) && lua_touserdata(L, 5) == &token);
  assert(lua_iscfunction(L, 6) && lua_tocfunction(L, 6) == identity);
  assert(lua_tothread(L, 7) != L && lua_status(L) == LUA_OK);
  assert(!lua_pushthread(L));
  return 8;
}

int main(void) {
  lua_State *L = luaL_newstate();
  assert(L);
  lua_State *T = lua_newthread(L);
  lua_pushnil(L);
  lua_pushboolean(L, 0);
  lua_pushinteger(L, 0);
  lua_pushnumber(L, 0.5);
  lua_pushlightuserdata(L, &token);
  lua_pushcfunction(L, identity);
  assert(lua_pushthread(L));
  lua_pushcclosure(L, inspect, 7);
  lua_xmove(L, T, 1);
  lua_gc(L, LUA_GCCOLLECT);
  lua_call(T, 0, 8);
  lua_xmove(T, L, 8);
  assert(lua_gettop(T) == 0 && lua_gettop(L) == 9);
  assert(lua_tothread(L, -2) == L && lua_rawequal(L, 1, -1));
  lua_close(L);
  puts("C API values across captures, GC and thread transfers OK");
  return 0;
}
