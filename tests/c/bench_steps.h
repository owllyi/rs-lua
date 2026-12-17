/* Same callback in the CLI-independent C host and Rust module benchmark. */
#ifndef RS_LUA_BENCH_STEPS_H
#define RS_LUA_BENCH_STEPS_H
#include "lua.h"
#include <stdlib.h>

static int tick(lua_State *T, int status, lua_KContext left) {
  if (status != LUA_YIELD || lua_gettop(T) != 1) abort();
  lua_Integer v = lua_tointeger(T, 1);
  lua_pop(T, 1);
  lua_pushinteger(T, v + 1);
  if (left == 1) return 1;
  return lua_yieldk(T, 1, left - 1, tick);
}

static int start(lua_State *T) {
  lua_KContext count = (lua_KContext)lua_tointeger(T, 1);
  lua_pop(T, 1);
  return lua_yieldk(T, 0, count, tick);
}

#endif
