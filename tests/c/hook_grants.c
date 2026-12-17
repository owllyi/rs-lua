/* A suspended hook can acquire extra room through several public APIs.
 * A failed growth and a hook's private scratch space grant no new slots. */
#include "alloc.h"
#include "lauxlib.h"
#include "lualib.h"
#include <stdio.h>

static int events, before, after;

static void stop_at_second(lua_State *T, lua_Debug *ar) {
  assert(ar->event == LUA_HOOKLINE);
  int top = lua_gettop(T);
  if (++events == 2) {
    before = top;
    assert(lua_checkstack(T, 88));
    assert(lua_gettop(T) == top && lua_yield(T, 0) == 0);
  } else if (events == 3) {
    after = top;
    lua_Debug frame;
    assert(lua_getstack(T, 0, &frame));
    assert(lua_getlocal(T, &frame, 1) && lua_istable(T, -1));
    lua_pop(T, 1);
  }
}

static void check(lua_State *L, Ledger *alloc, int i) {
  static const char *body[] = {
    NULL, NULL, NULL, NULL,
    "debug.getlocal(...,0,1)", "debug.setlocal(...,0,1,{41})",
    "debug.gethook(...)", "debug.sethook(...)",
    "debug.sethook(...,function() end,'l') debug.gethook(...)",
    "return coroutine.resume(..., 1, 2, 3, 4)"
  };
  static const int grant[] = {0, 17, 22, 0, 1, 1, 0, 1, 1, 4};
  lua_State *T = lua_newthread(L);
  const char *src = "local t={41}\nlocal a=t[1]\nlocal b=t[1]\nreturn a+b";
  assert(luaL_loadstring(T, src) == LUA_OK);
  events = before = after = 0;
  lua_sethook(T, stop_at_second, LUA_MASKLINE, 0);
  int n = 0;
  assert(lua_resume(T, L, 0, &n) == LUA_YIELD && !n && events == 2);
  assert(before == lua_gettop(T));
  if (i == 1) {
    assert(lua_checkstack(T, 17) && lua_checkstack(T, 3));
    lua_createtable(T, 0, 0);
    lua_pop(T, 1);
  } else if (i == 2) {
    luaL_checkstack(T, 22, NULL);
  } else if (i == 3) {
    alloc->fail_at = alloc->allocations + 1;
    assert(!lua_checkstack(T, 50000));
    assert(alloc->allocations >= alloc->fail_at);
    alloc->fail_at = 0;
  }
  lua_gc(L, LUA_GCCOLLECT);
  if (body[i]) {
    assert(luaL_loadstring(L, body[i]) == LUA_OK);
    lua_pushvalue(L, 1);
    assert(lua_pcall(L, 1, LUA_MULTRET, 0) == LUA_OK);
  }
  if (i == 9) {
    assert(lua_gettop(L) == 3 && lua_toboolean(L, 2) && lua_tointeger(L, 3) == 82);
    lua_pop(L, 2);
  } else {
    assert(lua_gettop(L) == 1 && before == lua_gettop(T));
    if (i == 7 || i == 8) lua_sethook(T, stop_at_second, LUA_MASKLINE, 0);
    lua_gc(L, LUA_GCCOLLECT);
    assert(lua_resume(T, L, 0, &n) == LUA_OK && n == 1 && lua_tointeger(T, 1) == 82);
  }
  assert(after - before == grant[i] && events == 4);
  printf("%d before %d grant %d actual %d events %d\n",
         i, before, grant[i], after - before, events);
  lua_pop(L, 1);
  lua_gc(L, LUA_GCCOLLECT);
}

int main(void) {
  Ledger alloc = {0};
  lua_State *L = lua_newstate(tracked_alloc, &alloc, 47);
  assert(L);
  luaL_openselectedlibs(L, LUA_GLIBK | LUA_DBLIBK | LUA_COLIBK, 0);
  for (int i = 0; i < 10; ++i) check(L, &alloc, i);
  lua_close(L);
  assert(!alloc.live && !alloc.bytes);
  return 0;
}
