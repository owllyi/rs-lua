/* Deny each allocation during a call with a mutable vararg table. A table
 * with nil holes must retain the numeric keys, count and object identities
 * through emergency collection, retry, propagation and state reuse. */
#include "emergency_track.h"
#include "lauxlib.h"
#include <stdio.h>

static const char source[] =
  "local function f(x, ...args) "
  "  local alias = args; alias[2] = x; alias[1] = nil; return alias, ... "
  "end "
  "local z = {}; return f(z, 17, nil, 33)";

static size_t one(int gen, size_t target, int budget) {
  Fault f = {0};
  lua_State *L = lua_newstate(fault_alloc, &f, 37);
  assert(L);
  if (gen) lua_gc(L, LUA_GCGEN);
  assert(luaL_loadbufferx(L, source, sizeof(source)-1, "=v", "t") == LUA_OK);
  lua_gc(L, LUA_GCSTOP);
  lua_pushvalue(L, 1);
  arm(L, &f, target, budget);
  int rc = lua_pcall(L, 0, LUA_MULTRET, 0);
  f.active = 0;
  if (budget) {
    assert(observed_retry(&f));
    assert(rc == (budget == 2 ? LUA_ERRMEM : LUA_OK));
  } else assert(rc == LUA_OK);
  if (rc != LUA_OK) {
    assert(lua_gettop(L) == 2);
    lua_settop(L, 1);
    lua_pushvalue(L, 1);
    assert(lua_pcall(L, 0, LUA_MULTRET, 0) == LUA_OK);
  }
  lua_gc(L, LUA_GCRESTART);
  lua_gc(L, LUA_GCCOLLECT);
  assert(lua_gettop(L) == 5 && lua_istable(L, 2) && lua_isnil(L, 3));
  assert(lua_istable(L, 4) && lua_tointeger(L, 5) == 33);
  lua_rawgeti(L, 2, 2);
  assert(lua_rawequal(L, -1, 4));
  lua_getfield(L, 2, "n");
  assert(lua_tointeger(L, -1) == 3);
  lua_close(L);
  assert(f.discarded == 1 && !f.ledger.live && !f.ledger.bytes);
  return f.req.requests;
}

int main(void) {
  for (int gen = 0; gen <= 1; ++gen) {
    size_t calls = one(gen, 0, 0);
    assert(calls > 0);
    for (size_t i = 1; i <= calls; ++i)
      for (int budget = 1; budget <= 2; ++budget)
        one(gen, i, budget);
    printf("vararg table %s %zu allocation retries and failures OK\n",
           gen ? "generational" : "incremental", calls);
  }
}
