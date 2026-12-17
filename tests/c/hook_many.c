/* Valid fixed requests end at 250 in Lua 5.5.1. LUA_MULTRET allows a
 * callback to produce many more actual results, including after a yield. */
#include "alloc.h"
#include "lauxlib.h"
#include <stdio.h>
enum { MANY = 70003 };
static int yielding, protected_call, relay, wanted, transfers, continued;

static int values(lua_State *T) {
  assert(lua_gettop(T) == 0 && lua_checkstack(T, MANY));
  for (int i = 1; i <= MANY; ++i) lua_pushinteger(T, 100 + i);
  return MANY;
}

static int resumed(lua_State *T, int status, lua_KContext ctx) {
  assert(status == LUA_YIELD && ctx == 17);
  return values(T);
}

static int worker(lua_State *T) {
  return yielding ? lua_yieldk(T, 0, 17, resumed) : values(T);
}

static void observe(lua_State *T, lua_Debug *ar) {
  assert(ar->event == LUA_HOOKRET && lua_getinfo(T, "fr", ar));
  int hit = lua_tocfunction(T, -1) == worker;
  lua_pop(T, 1);
  if (hit) {
    ++transfers;
    assert(ar->ftransfer == 1 && ar->ntransfer == MANY);
    assert(lua_getlocal(T, ar, MANY) && lua_tointeger(T, -1) == 100 + MANY);
    lua_pop(T, 1);
  }
}

static int verify(lua_State *T) {
  int n = wanted == LUA_MULTRET ? MANY : wanted;
  assert(lua_gettop(T) == n);
  for (int i = 1; i <= n; ++i) assert(lua_tointeger(T, i) == 100 + i);
  return n;
}

static int finish(lua_State *T, int status, lua_KContext ctx) {
  ++continued;
  assert(yielding && status == LUA_YIELD && ctx == 23);
  return verify(T);
}

static int bridge(lua_State *T) {
  assert(lua_checkstack(T, MANY + 16));
  if (relay) assert(luaL_loadstring(T, "local f=...; return f()") == LUA_OK);
  lua_pushcfunction(T, worker);
  if (protected_call)
    assert(lua_pcallk(T, relay, wanted, 0, 23, finish) == LUA_OK);
  else
    lua_callk(T, relay, wanted, 23, finish);
  assert(!yielding);
  return verify(T);
}
int main(void) {
  const int requests[] = {0, 1, 250, LUA_MULTRET};
  Ledger ledger = {0};
  lua_State *L = lua_newstate(tracked_alloc, &ledger, 17);
  assert(L);
  for (yielding = 0; yielding < 2; ++yielding)
    for (protected_call = 0; protected_call < 2; ++protected_call)
      for (relay = 0; relay < 2; ++relay)
        for (int i = 0; i < 4; ++i) {
          lua_State *T = lua_newthread(L);
          wanted = requests[i];
          continued = transfers = 0;
          lua_sethook(T, observe, LUA_MASKRET, 0);
          lua_pushcfunction(T, bridge);
          int n = 0, rc = lua_resume(T, L, 0, &n);
          if (yielding) {
            assert(rc == LUA_YIELD && n == 0);
            lua_gc(L, LUA_GCCOLLECT);
            rc = lua_resume(T, L, 0, &n);
          }
          assert(rc == LUA_OK && n == verify(T));
          assert(continued == yielding && transfers == 1);
          printf("%d/%d/%d wanted %d actual %d kept %d\n", yielding,
                 protected_call, relay, wanted, MANY, n);
          lua_pop(L, 1);
          lua_gc(L, LUA_GCCOLLECT);
        }
  lua_close(L);
  assert(!ledger.bytes && !ledger.live);
}
