// One Linux DSO shared by both CLIs and all native host runs.
#define _POSIX_C_SOURCE 200809L
#include "lauxlib.h"
#include <time.h>

int workload_clock(lua_State *L) {
  struct timespec t;
  if (clock_gettime(CLOCK_THREAD_CPUTIME_ID, &t)) return luaL_error(L, "clock_gettime failed");
  lua_pushinteger(L, (lua_Integer)t.tv_sec * 1000000000 + t.tv_nsec);
  return 1;
}

static int analyze(lua_State *L) {
  size_t n;
  const unsigned char *s = (const unsigned char *)luaL_checklstring(L, 1, &n);
  luaL_argcheck(L, n >= 4 && !(n % 2), 1, "invalid frame");
  lua_Integer total = 0;
  int peak = 0;
  for (size_t i = 2; i < n; i += 2) {
    int x = s[i] + 256 * s[i + 1];
    if (x >= 32768) x -= 65536;
    total += x;
    if (x < 0) x = -x;
    if (x > peak) peak = x;
  }
  lua_pushinteger(L, s[0] + 256 * s[1]);
  lua_pushinteger(L, total);
  lua_pushinteger(L, peak);
  return 3;
}

int luaopen_telemetry(lua_State *L) {
  static const luaL_Reg functions[] = {{"analyze", analyze}, {NULL, NULL}};
  luaL_newlib(L, functions);
  return 1;
}
