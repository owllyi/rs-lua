/* The auxiliary string table is visible before the first writer callback,
 * even for a stripped constant-only chunk. Its allocation can fail. */
#include "emergency_track.h"
#include "lauxlib.h"
#include <stdio.h>

typedef struct {
  Fault fault;
  int budget, calls;
} Trial;

static int writer(lua_State *L, const void *p, size_t n, void *ud) {
  Trial *t = ud;
  (void)p;
  (void)n;
  if (!t->calls++)
    printf("top %d type %s\n", lua_gettop(L), luaL_typename(L, -1));
  assert(lua_gettop(L) == 2 && lua_istable(L, -1) && lua_isfunction(L, 1));
  return 0;
}

static int run(lua_State *L) {
  Trial *t = lua_touserdata(L, lua_upvalueindex(1));
  arm(L, &t->fault, 1, t->budget);
  assert(lua_dump(L, writer, t, 1) == 0);
  assert(lua_gettop(L) == 1 && lua_isfunction(L, 1));
  return 0;
}

int main(void) {
  for (int budget = 0; budget <= 2; ++budget) {
    Trial t = {.budget = budget};
    lua_State *L = lua_newstate(fault_alloc, &t.fault, 39);
    assert(L);
    lua_gc(L, LUA_GCSTOP);
    lua_pushlightuserdata(L, &t);
    lua_pushcclosure(L, run, 1);
    assert(luaL_loadstring(L, "return 42") == LUA_OK);
    int rc = lua_pcall(L, 1, 0, 0);
    t.fault.active = 0;
    if (budget) assert(observed_retry(&t.fault));
    assert(rc == (budget == 2 ? LUA_ERRMEM : LUA_OK));
    assert((t.calls == 0) == (budget == 2));
    printf("budget %d callbacks %d status %d\n", budget, t.calls, rc);
    lua_close(L);
    assert(!t.fault.ledger.live && !t.fault.ledger.bytes);
  }
}
