/* Test-only subset for the pinned zero-byte userdata excerpts. */
#include "lauxlib.h"
#include <string.h>

static int create(lua_State *L) {
  luaL_argcheck(L, luaL_checkinteger(L, 1) == 0, 1, "expected size zero");
  lua_Integer slots = luaL_optinteger(L, 2, 0);
  luaL_argcheck(L, slots == 0 || slots == 1, 2, "unsupported slot count");
  lua_newuserdatauv(L, 0, (int)slots);
  return 1;
}

/* Only the single instruction used by coroutine.lua:717. */
static int test_yield(lua_State *L) {
  size_t len;
  const char *cmd = luaL_checklstring(L, 1, &len);
  luaL_argcheck(L, len == 7 && !memcmp(cmd, "yield 1", 7), 1, "expected yield 1");
  return lua_yield(L, 1);
}

int luaopen_testud(lua_State *L) {
  lua_newtable(L);
  lua_pushcfunction(L, test_yield);
  lua_setfield(L, -2, "testC");
  lua_pushcfunction(L, create);
  lua_setfield(L, -2, "newuserdata");
  return 1;
}
