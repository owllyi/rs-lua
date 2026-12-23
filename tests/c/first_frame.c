/* The sentinel frame is never a visible call. On LP64 the first host
 * invocation needs a separate 64-byte CallInfo, which may fail to allocate. */
#include "emergency_track.h"
#include "lauxlib.h"
#include <stdio.h>

static int entered;
static int check(lua_State *L) {
  lua_Debug ar;
  ++entered;
  assert(lua_getstack(L, 0, &ar));
  assert(!lua_getstack(L, 1, &ar));
  lua_pushinteger(L, 42);
  return 1;
}

static void one(int gen, int budget) {
  Fault f = {0};
  lua_State *L = lua_newstate(fault_alloc, &f, 37);
  lua_Debug ar;
  assert(L && !lua_getstack(L, 0, &ar));
  if (gen) lua_gc(L, LUA_GCGEN);
  lua_gc(L, LUA_GCSTOP);
  lua_pushcfunction(L, check);
  entered = 0;
  arm(L, &f, 1, budget);
  int status = lua_pcall(L, 0, 1, 0);
  f.active = 0;
  assert(f.req.requests >= 1);
  if (budget) {
    assert(observed_retry(&f));
    assert(!f.req.address && f.req.size == 64);
  }
  assert(!lua_getstack(L, 0, &ar));
  assert(lua_gettop(L) == 1);
  if (budget == 2) {
    assert(status == LUA_ERRMEM && !entered);
    lua_pop(L, 1);
    lua_pushcfunction(L, check);
    status = lua_pcall(L, 0, 1, 0);
  }
  assert(status == LUA_OK && entered == 1 && lua_tointeger(L, 1) == 42);
  assert(!lua_getstack(L, 0, &ar));
  lua_close(L);
  assert(f.discarded == 1 && !f.ledger.live && !f.ledger.bytes);
}

int main(void) {
  for (int gen = 0; gen < 2; ++gen)
    for (int budget = 0; budget < 3; ++budget)
      one(gen, budget);
  puts("first frame, retry and state reuse OK");
}
