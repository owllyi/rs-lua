#include "alloc.h"
#include <stdio.h>

#ifdef NDEBUG
#error "This host requires active assertions"
#endif

/* A public-API comparison for the two distinct conditions at
 * api.lua 1302-1311. The release SDK has a larger stack limit than
 * ltests.h. Use separate states so the first cannot pre-grow the second. */
int main(void) {
  Ledger host = {0};
  lua_State *L = lua_newstate(tracked_alloc, &host, 89);
  assert(L);
  assert(lua_checkstack(L, 500000));
  assert(lua_gettop(L) == 0 && lua_status(L) == LUA_OK);
  lua_close(L);
  assert(!host.live && !host.bytes);

  L = lua_newstate(tracked_alloc, &host, 90);
  assert(L);
  lua_pushinteger(L, 71);
  size_t before = host.bytes;
  host.fail_at = host.allocations + 1;
  assert(!lua_checkstack(L, 5000));
  assert(host.allocations >= host.fail_at && host.bytes == before);
  assert(lua_status(L) == LUA_OK && lua_gettop(L) == 1 && lua_tointeger(L, 1) == 71);
  host.fail_at = 0;
  assert(lua_checkstack(L, 5000));
  lua_gc(L, LUA_GCCOLLECT);  /* A public reservation survives collection. */
  for (int i = 1; i <= 5000; ++i) lua_pushinteger(L, i);
  assert(lua_gettop(L) == 5001 && lua_tointeger(L, 1) == 71 && lua_tointeger(L, -1) == 5000);
  lua_close(L);
  assert(!host.live && !host.bytes);
  puts("lua_checkstack release limit, rejected growth and recovery OK");
  return 0;
}
