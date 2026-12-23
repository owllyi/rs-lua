/* A host entering a wide Lua function must grow its value stack before
 * reserving the first CallInfo. Both failures leave a reusable state. */
#include "emergency_track.h"
#include "lauxlib.h"
#include <stdio.h>

static void one(int gen, size_t target, int budget) {
  Fault f = {0};
  lua_State *L = lua_newstate(fault_alloc, &f, 37);
  assert(L);
  if (gen) lua_gc(L, LUA_GCGEN);
  char code[2048] = "local x0";
  for (int i = 1; i < 150; ++i)
    sprintf(code + strlen(code), ",x%d", i);
  strcat(code, "; return x149, 42");
  assert(luaL_loadstring(L, code) == LUA_OK);
  lua_gc(L, LUA_GCSTOP);
  lua_pushvalue(L, 1);
  arm(L, &f, target, budget);
  int status = lua_pcall(L, 0, LUA_MULTRET, 0);
  f.active = 0;
  /* luaD_reallocstack suppresses emergency GC during stack relocation. A failed
   * CallInfo allocation can be retried. */
  if (target == 1) {
    assert(f.req.denied == 1 && !f.req.retries);
  } else {
    assert(observed_retry(&f));
  }
  assert(target == 1 ? (f.req.address && f.req.size > f.req.old)
                     : (!f.req.address && f.req.size == 64));
  lua_Debug ar;
  assert(!lua_getstack(L, 0, &ar));
  if (target == 1 || budget == 2) {
    assert(status == LUA_ERRMEM && lua_gettop(L) == 2);
    lua_pop(L, 1);
    lua_pushvalue(L, 1);
    status = lua_pcall(L, 0, LUA_MULTRET, 0);
  }
  assert(status == LUA_OK && lua_gettop(L) == 3);
  assert(lua_isnil(L, 2) && lua_tointeger(L, 3) == 42);
  lua_close(L);
  assert(f.discarded == 1 && !f.ledger.live && !f.ledger.bytes);
}
int main(void) {
  for (int gen = 0; gen < 2; ++gen)
    for (size_t target = 1; target <= 2; ++target)
      for (int budget = 1; budget <= (target == 1 ? 1 : 2); ++budget)
        one(gen, target, budget);
  puts("wide Lua entry, stack before frame OK");
}
