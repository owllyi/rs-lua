/* A child inherits hook settings, not the parent's remaining instruction
   count. Closing and reusing that child exercises the per-thread counter. */
#include "lauxlib.h"
#include "lualib.h"
#include <assert.h>
#include <stdio.h>
#include <string.h>

static int fail_next;
static int pause_next;
static int reschedule;
static void observe(lua_State *L, lua_Debug *ar) {
  assert(lua_getinfo(L, "l", ar));
  printf(" %d/%d", ar->event, ar->currentline);
  if (reschedule && ar->event == LUA_HOOKCOUNT) {
    reschedule = 0;
    lua_sethook(L, observe, lua_gethookmask(L), lua_gethookcount(L));
  }
  if (pause_next && ar->event == LUA_HOOKCOUNT) {
    pause_next = 0;
    lua_yield(L, 0);
    return;
  }
  if (fail_next) { fail_next = 0; luaL_error(L, "hook failed"); }
}

static void run(lua_State *L, lua_State *T, const char *source, int status) {
  int n = 0;
  assert(lua_gettop(T) == 0);
  assert(luaL_loadbuffer(T, source, strlen(source), "=child") == LUA_OK);
  assert(lua_resume(T, L, 0, &n) == status);
  if (status == LUA_OK) assert(n == 1 && lua_tointeger(T, -1) == 10);
  if (status == LUA_YIELD) {
    assert(n == 1 && lua_tointeger(T, -1) == 42);
    lua_pop(T, n);
  }
  printf(" | %d", status);
  assert(lua_closethread(T, L) == (status == LUA_ERRRUN ? status : LUA_OK));
  lua_settop(T, 0);
  puts("");
}

static void rearm(lua_State *L, lua_State *T, int mask, int period) {
  int n = 0;
  assert(luaL_loadstring(T, "local x = coroutine.yield(42); x = x + 1; return x") == LUA_OK);
  assert(lua_resume(T, L, 0, &n) == LUA_YIELD && n == 1);
  lua_sethook(T, observe, mask, period);
  printf(" rearmed");
  assert(lua_resume(T, L, 1, &n) == LUA_OK && n == 1 && lua_tointeger(T, -1) == 43);
  assert(lua_closethread(T, L) == LUA_OK);
  puts("");
}

static void check(lua_State *L, int mask, int period) {
  printf("mask=%d period=%d", mask, period);
  lua_sethook(L, observe, mask, period);
  assert(luaL_dostring(L, "local x=5; x=x+1") == LUA_OK);
  lua_State *T = lua_newthread(L);
  lua_sethook(L, NULL, 0, 0);
  puts("");
  const char *body = "local x=0\nfor i=1,4 do\n x=x+i\nend\nreturn x";
  run(L, T, body, LUA_OK);
  run(L, T, "local x <close> = setmetatable({}, {__close=function() end})\n"
            "coroutine.yield(42)", LUA_YIELD);
  run(L, T, body, LUA_OK);
  run(L, T, "local function f() error('stop') end\nreturn f()", LUA_ERRRUN);
  run(L, T, body, LUA_OK);
  rearm(L, T, mask, period);
  reschedule = 1;
  run(L, T, body, LUA_OK);
  assert(!reschedule);
  pause_next = 1;
  int n = 0;
  assert(luaL_loadstring(T, body) == LUA_OK);
  assert(lua_resume(T, L, 0, &n) == LUA_YIELD && n == 0);
  assert(lua_closethread(T, L) == LUA_OK);
  puts(" closed after hook yield");
  run(L, T, body, LUA_OK);
  /* A hook error escaping resume leaves dispatch disabled after reset. */
  fail_next = 1;
  run(L, T, body, LUA_ERRRUN);
  assert(!fail_next);
  run(L, T, body, LUA_OK);
  assert(lua_gethook(T) == observe && lua_gethookmask(T) == mask);
  assert(lua_gethookcount(T) == period);
  lua_pop(L, 1);
}

int main(void) {
  lua_State *L = luaL_newstate();
  assert(L);
  luaL_openlibs(L);
  for (int period = 1; period <= 9; ++period) {
    check(L, LUA_MASKCOUNT, period);
    check(L, LUA_MASKCOUNT | LUA_MASKLINE, period);
    check(L, LUA_MASKCOUNT | LUA_MASKLINE | LUA_MASKCALL | LUA_MASKRET, period);
  }
  lua_close(L);
  return 0;
}
