/* Public stack reservations during a suspension remain visible to the
 * next hook on this activation. Reservations inside a hook are temporary. */
#include "alloc.h"
#include "lauxlib.h"
#include "lualib.h"
#include <stdint.h>
#include <stdio.h>

enum { NONE, DIRECT, DEBUG_LIB };
static int events, yielded, mask, strategy, every, expected;
static uint64_t digest;

static void observe(lua_State *T) {
  int top = lua_gettop(T);
  digest = digest * 131 + top;
  for (int d = 0; d < 4; ++d) {
    lua_Debug ar;
    if (!lua_getstack(T, d, &ar)) break;
    assert(lua_getinfo(T, "nSltru", &ar));
    digest = digest * 131 + ar.currentline;
    digest = digest * 131 + ar.istailcall;
    digest = digest * 131 + ar.ntransfer;
    digest = digest * 131 + ar.ftransfer;
  }
  assert(lua_gettop(T) == top);
}

static void pause_now(lua_State *T, lua_Debug *ar) {
  ++events;
  assert(events < 300);
  if (events == 2 && mask == LUA_MASKLINE && every == 1)
    assert(lua_gettop(T) == expected);
  observe(T);
  int before = lua_gettop(T);
  assert(lua_checkstack(T, 1024 + events) && lua_gettop(T) == before);
  if ((ar->event == LUA_HOOKLINE || ar->event == LUA_HOOKCOUNT) &&
      events % every == 0 && lua_status(T) == LUA_OK) {
    ++yielded;
    assert(lua_yield(T, 0) == 0);
  }
}

static void run(lua_State *L, int period) {
  static const int output[] = {16, 12, 13, 377, 3, 3, 4};
  const char *src =
    "local function sum(x,...)\n"
    " local a,b,c=...\n"
    " local z=x+a\n"
    " return z,b,c\n"
    "end\n"
    "local function relay(x,...) return sum(x,...) end\n"
    "local function same(a,...t) t[2]=t[2]+1;return a,... end\n"
    "local a,b,c=relay(same(7,9,11,13))\n"
    "local t={relay(5,10,20,30)}\n"
    "local n=t[1]+t[2]+t[3]\n"
    "for k=1,3 do n=n+relay(k,102,19,17) end\n"
    "return a,b,c,n,relay(1,2,3,4)";
  lua_State *T = lua_newthread(L);
  assert(luaL_loadbufferx(T, src, strlen(src), "=reserve", "t") == LUA_OK);
  events = yielded = expected = 0;
  digest = 0;
  lua_sethook(T, pause_now, mask, period);
  int n = 0, status = lua_resume(T, L, 0, &n);
  while (status == LUA_YIELD) {
    assert(!n && yielded < 300);
    observe(T);
    int top = lua_gettop(T);
    expected = top;
    if (strategy == DIRECT) {
      assert(lua_checkstack(T, 113));
      expected += 113;
    } else if (strategy == DEBUG_LIB) {
      lua_pushvalue(L, 1);
      lua_pushvalue(L, 2);
      assert(lua_pcall(L, 1, 1, 0) == LUA_OK && lua_istable(L, -1));
      lua_pop(L, 1);
      expected += 3;
    }
    assert(lua_gettop(T) == top);
    lua_gc(L, LUA_GCCOLLECT);
    if (strategy == DIRECT) lua_pushinteger(T, 42);
    status = lua_resume(T, L, strategy == DIRECT, &n);
  }
  assert(status == LUA_OK && n == 7 && yielded > 0);
  for (int i = 0; i < n; ++i) assert(lua_tointeger(T, i + 1) == output[i]);
  printf("%d %d %d %d events %d yields %d digest %016llx\n", strategy, mask,
         every, period, events, yielded, (unsigned long long)digest);
  lua_pop(L, 1);
  lua_gc(L, LUA_GCCOLLECT);
}

int main(void) {
  Ledger ledger = {0};
  lua_State *L = lua_newstate(tracked_alloc, &ledger, 97);
  assert(L);
  luaL_openselectedlibs(L, LUA_GLIBK | LUA_DBLIBK, 0);
  assert(luaL_loadstring(L, "local co=...; return debug.getinfo(co,0,'rflL')") == LUA_OK);
  const int masks[] = {LUA_MASKLINE, LUA_MASKCOUNT,
                       LUA_MASKLINE | LUA_MASKCOUNT | LUA_MASKCALL | LUA_MASKRET};
  for (strategy = NONE; strategy <= DEBUG_LIB; ++strategy) {
    for (int i = 0; i < 3; ++i) {
      mask = masks[i];
      for (every = 1; every <= 2; ++every)
        for (int period = 1; period <= 3; ++period) run(L, period);
    }
  }
  lua_close(L);
  assert(!ledger.live && !ledger.bytes);
  return 0;
}
