/* Inspect and edit a suspended thread. Its Lua frame can be a tail call,
 * with hidden varargs or a materialized named vararg table. */
#include "alloc.h"
#include "lauxlib.h"
#include "lualib.h"
#include <limits.h>
#include <stdio.h>

static int calls, returns, tails;
static void record(lua_State *L, lua_Debug *event) {
  lua_Debug at;
  assert(lua_getstack(L, 0, &at) && lua_getinfo(L, "nStr", &at));
  assert(lua_getinfo(L, "nStr", event));
  assert(event->ntransfer == at.ntransfer && event->ftransfer == at.ftransfer);
  assert(event->istailcall == at.istailcall);
  if (event->event == LUA_HOOKTAILCALL) {
    ++tails;
    assert(at.istailcall && at.ftransfer == 1 && at.ntransfer == 1);
  } else if (event->event == LUA_HOOKCALL) ++calls;
  else {
    assert(event->event == LUA_HOOKRET);
    ++returns;
  }
}

static int pause_here(lua_State *T) { return lua_yield(T, lua_gettop(T)); }

static void change(lua_State *T, lua_Debug *ar, int n, const char *expected, int v) {
  int before = lua_gettop(T);
  lua_pushinteger(T, v);
  const char *name = lua_setlocal(T, ar, n);
  if (expected) {
    assert(name && !strcmp(name, expected));
    assert(lua_gettop(T) == before && lua_getlocal(T, ar, n));
    assert(lua_isinteger(T, -1) && lua_tointeger(T, -1) == v);
  } else {
    assert(!name && lua_gettop(T) == before + 1 && lua_tointeger(T, -1) == v);
  }
  lua_pop(T, 1);
}

static void run(lua_State *L, int hooks, int named, int tail) {
  char code[512];
  snprintf(code, sizeof(code),
           "local function work(x,...%s)\n"
           " %s local y=x+1\n"
           " local function read() return x end\n"
           " local r=pause_here(x,y,...)\n"
           " return read(),y,r,...\nend\n"
           "%swork(7,8,nil,10,11)%s",
           named ? "t" : "", named ? "t[2]=23" : "",
           tail ? "return " : "local a,b,c,d,e,f,g=", tail ? "" : "\nreturn a,b,c,d,e,f,g");
  lua_State *T = lua_newthread(L);
  assert(luaL_loadbufferx(T, code, strlen(code), "=frames", "t") == LUA_OK);
  calls = returns = tails = 0;
  if (hooks) lua_sethook(T, record, LUA_MASKCALL | LUA_MASKRET, 0);
  int n = 0;
  assert(lua_resume(T, L, 0, &n) == LUA_YIELD && n == 6 && lua_gettop(T) == n);
  lua_Debug ar, top, inactive;
  assert(!lua_getstack(T, INT_MIN, &ar) && !lua_getstack(T, -1, &ar));
  assert(!lua_getstack(T, INT_MAX, &ar) && !lua_getstack(T, 3, &ar));
  assert(lua_getstack(T, 2, &ar) == !tail);
  assert(lua_getstack(T, 0, &top) && lua_getstack(T, 1, &ar));
  assert(lua_checkstack(T, 24000));
  lua_gc(L, LUA_GCCOLLECT);
  assert(lua_getinfo(T, "rSf", &top) && lua_tocfunction(T, -1) == pause_here);
  assert(top.ntransfer == 0 && top.ftransfer == 0);
  lua_pop(T, 1);
  assert(lua_getinfo(T, "LfnSrutlfL", &ar) && lua_gettop(T) == n + 2);
  assert(!strcmp(ar.what, "Lua") && ar.currentline == 4 && ar.istailcall == tail);
  assert(ar.nparams == 1 && ar.isvararg && !ar.ftransfer && !ar.ntransfer);
  assert(lua_isfunction(T, -2) && lua_istable(T, -1));
  lua_rawgeti(T, -1, ar.currentline);
  assert(lua_toboolean(T, -1));
  lua_pop(T, 2);
  assert(!strcmp(lua_getlocal(T, NULL, 1), "x") && !lua_getlocal(T, NULL, -1));
  assert(!lua_getinfo(T, ">f?L", &inactive));
  assert(lua_isfunction(T, -2) && lua_istable(T, -1) && lua_gettop(T) == n + 2);
  lua_pop(T, 2);
  assert(!lua_getlocal(T, &ar, INT_MIN) && !lua_getlocal(T, &ar, INT_MAX));
  assert(!lua_getlocal(T, &ar, 0) && !lua_getlocal(T, &ar, -5));
  assert(!strcmp(lua_getlocal(T, &ar, 2), named ? "t" : "(vararg table)"));
  assert(named ? lua_istable(T, -1) : lua_isnil(T, -1));
  lua_pop(T, 1);
  change(T, &ar, 0, NULL, 77);
  change(T, &ar, -5, NULL, 78);
  change(T, &ar, INT_MAX, NULL, 79);
  change(T, &ar, 1, "x", 99);
  change(T, &ar, 3, "y", 100);
  for (int k = 1; k <= 4; ++k)
    change(T, &ar, -k, named ? NULL : "(vararg)", 100 + k);
  assert(lua_gettop(T) == n && lua_status(T) == LUA_YIELD);
  lua_pop(T, n);
  lua_pushinteger(T, 32);
  assert(lua_resume(T, L, 1, &n) == LUA_OK && n == 7);
  const int fixed[] = {99, 100, 32, 8, 23, 10, 11};
  for (int i = 0; i < n; ++i) {
    int expected = named || i < 3 ? fixed[i] : 98 + i;
    assert(lua_isinteger(T, i + 1) && lua_tointeger(T, i + 1) == expected);
  }
  assert(!lua_getstack(T, 0, &ar) && tails == hooks * tail);
  printf("suspended %d/%d/%d calls %d returns %d tails %d\n", hooks, named, tail,
         calls, returns, tails);
  lua_pop(L, 1);
  lua_gc(L, LUA_GCCOLLECT);
}

int main(int argc, char **argv) {
  Ledger ledger = {0};
  lua_State *L = lua_newstate(tracked_alloc, &ledger, 25);
  assert(L);
  lua_register(L, "pause_here", pause_here);
  for (int hooks = 0; hooks < 2; ++hooks)
    for (int named = 0; named < 2; ++named)
      for (int tail = 0; tail < 2; ++tail)
        run(L, hooks, named, tail);
  luaL_openselectedlibs(L, LUA_GLIBK | LUA_DBLIBK | LUA_COLIBK, 0);
  const char *file = argc > 1 ? argv[1] : "tests/lua/debug_frames.lua";
  int rc = luaL_loadfilex(L, file, "t");
  if (rc == LUA_OK) rc = lua_pcall(L, 0, 1, 0);
  if (rc) fprintf(stderr, "debug_frames %d %s\n", rc, lua_tostring(L, -1));
  assert(rc == LUA_OK && lua_toboolean(L, -1));
  lua_close(L);
  assert(!ledger.live && !ledger.bytes);
  return 0;
}
