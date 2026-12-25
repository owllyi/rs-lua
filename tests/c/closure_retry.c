/* Create mutually shared captures, including a local recursive function
 * whose destination is itself captured. Deny each allocation in turn. */
#include "emergency_track.h"
#include "lauxlib.h"
#include <stdio.h>

static const char program[] =
  "local x,y={},{}\n"
  "local function f(n) if n>0 then return f(n-1) end return x,y end\n"
  "local function set(v) x=v; return y end\n"
  "return f,set,x,y";

static size_t run(int gen, size_t target, int budget) {
  Fault f = {0};
  lua_State *L = lua_newstate(fault_alloc, &f, 41);
  assert(L);
  if (gen) lua_gc(L, LUA_GCGEN);
  assert(luaL_loadbuffer(L, program, sizeof program - 1, "=captures") == LUA_OK);
  lua_gc(L, LUA_GCSTOP);
  lua_pushvalue(L, 1);
  arm(L, &f, target, budget);
  int rc = lua_pcall(L, 0, 4, 0);
  f.active = 0;
  if (budget) assert(observed_retry(&f));
  assert(rc == (budget == 2 ? LUA_ERRMEM : LUA_OK));
  if (rc != LUA_OK) {
    assert(lua_gettop(L) == 2);
    lua_pop(L, 1);
    lua_pushvalue(L, 1);
    assert(lua_pcall(L, 0, 4, 0) == LUA_OK);
  }
  lua_gc(L, LUA_GCRESTART);
  lua_gc(L, LUA_GCCOLLECT);
  assert(lua_gettop(L) == 5 && lua_istable(L, 4) && lua_istable(L, 5));
  assert(lua_upvalueid(L, 2, 2) == lua_upvalueid(L, 3, 1));
  assert(lua_upvalueid(L, 2, 3) == lua_upvalueid(L, 3, 2));
  lua_pushvalue(L, 2);
  lua_pushinteger(L, 3);
  lua_call(L, 1, 2);
  assert(lua_rawequal(L, 4, -2) && lua_rawequal(L, 5, -1));
  lua_pop(L, 2);
  lua_pushvalue(L, 3);
  lua_pushinteger(L, 42);
  lua_call(L, 1, 1);
  assert(lua_rawequal(L, 5, -1));
  lua_gc(L, LUA_GCCOLLECT);
  lua_pushvalue(L, 2);
  lua_pushinteger(L, 2);
  lua_call(L, 1, 2);
  assert(lua_tointeger(L, -2) == 42 && lua_rawequal(L, 5, -1));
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
    printf("recursive closure %s %zu allocations OK\n",
           gen ? "generational" : "incremental", count);
  }
}
