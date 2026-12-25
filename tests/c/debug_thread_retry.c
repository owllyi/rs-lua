/* Force emergency collection from the inspected thread, then reuse both
 * stacks. Every VM enumerates its own allocation sites. */
#include "emergency_track.h"
#include "lauxlib.h"
#include "lualib.h"
#include <stdio.h>

static size_t run(int gen, size_t site, int budget) {
  Fault f = {0};
  lua_State *L = lua_newstate(fault_alloc, &f, 39);
  assert(L);
  luaL_openlibs(L);
  if (gen) lua_gc(L, LUA_GCGEN);
  assert(luaL_dostring(L,
      "local t=coroutine.create(function() end)\n"
      "local function fn()\n return 42\n end\n"
      "return function() return debug.getinfo(t,fn,'Lf').activelines[3] end") == LUA_OK);
  lua_gc(L, LUA_GCSTOP);
  lua_pushvalue(L, 1);
  arm(L, &f, site, budget);
  int rc = lua_pcall(L, 0, 1, 0);
  f.active = 0;
  if (budget) assert(observed_retry(&f));
  assert(rc == (budget == 2 ? LUA_ERRMEM : LUA_OK));
  if (!rc) assert(lua_toboolean(L, -1));
  lua_settop(L, 1);
  lua_gc(L, LUA_GCCOLLECT);
  assert(lua_pcall(L, 0, 1, 0) == LUA_OK && lua_toboolean(L, -1));
  lua_close(L);
  assert(!f.ledger.live && !f.ledger.bytes);
  return f.req.requests;
}

int main(void) {
  for (int gen = 0; gen < 2; ++gen) {
    size_t count = run(gen, 0, 0);
    assert(count);
    for (size_t i = 1; i <= count; ++i)
      for (int budget = 1; budget <= 2; ++budget)
        run(gen, i, budget);
    printf("mode %d: %zu sites\n", gen, count);
  }
}
