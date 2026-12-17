#define _POSIX_C_SOURCE 200809L
#include "lauxlib.h"
#include <time.h>

_Static_assert(_Generic((lua_Integer)0, long long: 1, default: 0),
               "expected default Lua integer ABI");

#ifdef RUST_MODULE
extern int rust_limit(lua_State *L);
#else
/* Keep the same validation and a separate scalar leaf in both builds. */
static __attribute__((noinline)) int c_limit(lua_State *L) {
  lua_Integer x = lua_tointeger(L, 1);
  lua_Integer lo = lua_tointeger(L, 2);
  lua_Integer hi = lua_tointeger(L, 3);
  lua_Integer y = x < lo ? lo : x > hi ? hi : x;
  lua_pushinteger(L, y);
  lua_pushboolean(L, x != y);
  return 2;
}
#endif

int checked_limit(lua_State *L) {
  for (int i = 1; i <= 3; ++i)
    luaL_argcheck(L, lua_isinteger(L, i), i, "expected integer");
  luaL_argcheck(L, lua_tointeger(L, 2) <= lua_tointeger(L, 3), 3, "empty interval");
#ifdef RUST_MODULE
  return rust_limit(L);
#else
  return c_limit(L);
#endif
}

#ifndef RUST_MODULE
int luaopen_limitc(lua_State *L) {
  lua_pushcfunction(L, checked_limit);
  return 1;
}

int thread_clock(lua_State *L) {
  struct timespec t;
  if (clock_gettime(CLOCK_THREAD_CPUTIME_ID, &t)) return luaL_error(L, "clock failed");
  lua_pushinteger(L, (lua_Integer)t.tv_sec * 1000000000 + t.tv_nsec);
  return 1;
}
#endif
