/* An open SETLIST with hash entries must resize the table, replacing the
 * hash even when one of its numeric keys becomes an array index. */
#include "emergency_track.h"
#include "lauxlib.h"
#include <stdio.h>

static void arguments(lua_State *L) {
  lua_pushvalue(L, 1);
  lua_pushnil(L);
  lua_pushinteger(L, 3);
  lua_pushnil(L);
  lua_pushinteger(L, 5);
}

static size_t run(int gen, size_t target, int budget) {
  Fault f = {0};
  lua_State *L = lua_newstate(fault_alloc, &f, 37);
  assert(L);
  if (gen) lua_gc(L, LUA_GCGEN);
  assert(luaL_loadstring(L, "local o={}; return o,{label=o,[2]=99,[21]=o,1,...}") == LUA_OK);
  lua_gc(L, LUA_GCSTOP);
  arguments(L);
  arm(L, &f, target, budget);
  int rc = lua_pcall(L, 4, LUA_MULTRET, 0);
  f.active = 0;
  if (budget) assert(observed_retry(&f));
  assert(rc == (budget == 2 ? LUA_ERRMEM : LUA_OK));
  if (rc != LUA_OK) {
    assert(lua_gettop(L) == 2);
    lua_pop(L, 1);
    arguments(L);
    assert(lua_pcall(L, 4, LUA_MULTRET, 0) == LUA_OK);
  }
  lua_gc(L, LUA_GCRESTART);
  lua_gc(L, LUA_GCCOLLECT);
  assert(lua_gettop(L) == 3 && lua_istable(L, 2) && lua_istable(L, 3));
  for (int i = 1; i <= 5; ++i) {
    lua_rawgeti(L, 3, i);
    assert(i % 2 ? lua_tointeger(L, -1) == i : lua_isnil(L, -1));
    lua_pop(L, 1);
  }
  lua_rawgeti(L, 3, 21);
  lua_getfield(L, 3, "label");
  assert(lua_rawequal(L, -1, 2) && lua_rawequal(L, -2, 2));
  lua_close(L);
  assert(f.discarded == 1 && !f.ledger.live && !f.ledger.bytes);
  return f.req.requests;
}

int main(void) {
  for (int gen = 0; gen <= 1; ++gen) {
    size_t count = run(gen, 0, 0);
    assert(count > 0);
    for (size_t i = 1; i <= count; ++i)
      for (int budget = 1; budget <= 2; ++budget)
        run(gen, i, budget);
    printf("open list %s %zu allocation retries and failures OK\n",
           gen ? "generational" : "incremental", count);
  }
}
