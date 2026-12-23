/* Exercise lua_createtable, array writes and the final count-field write
 * separately from the VM's named vararg table construction. */
#include "emergency_track.h"
#include "lauxlib.h"
#include "lualib.h"
#include <stdio.h>

static void arguments(lua_State *L) {
  lua_pushvalue(L, 1);
  lua_pushvalue(L, 2);
  lua_pushnil(L);
  lua_pushvalue(L, 2);
  lua_pushnil(L);
}

static size_t run(int gen, size_t target, int budget) {
  Fault f = {0};
  lua_State *L = lua_newstate(fault_alloc, &f, 37);
  assert(L);
  if (gen) lua_gc(L, LUA_GCGEN);
  luaL_requiref(L, LUA_TABLIBNAME, luaopen_table, 0);
  lua_getfield(L, -1, "pack");
  lua_remove(L, 1);
  lua_newtable(L);
  lua_gc(L, LUA_GCSTOP);
  arguments(L);
  arm(L, &f, target, budget);
  int status = lua_pcall(L, 4, 1, 0);
  f.active = 0;
  if (budget) assert(observed_retry(&f));
  assert(status == (budget == 2 ? LUA_ERRMEM : LUA_OK));
  assert(lua_gettop(L) == 3);
  if (status != LUA_OK) {
    lua_pop(L, 1);
    arguments(L);
    assert(lua_pcall(L, 4, 1, 0) == LUA_OK);
  }
  lua_gc(L, LUA_GCRESTART);
  lua_gc(L, LUA_GCCOLLECT);
  assert(lua_istable(L, 3));
  for (int i = 1; i <= 4; ++i) {
    lua_rawgeti(L, 3, i);
    assert(i % 2 ? lua_rawequal(L, -1, 2) : lua_isnil(L, -1));
    lua_pop(L, 1);
  }
  lua_getfield(L, 3, "n");
  assert(lua_isinteger(L, -1) && lua_tointeger(L, -1) == 4);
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
    printf("pack %s retries and failures OK\n", gen ? "generational" : "incremental");
  }
}
