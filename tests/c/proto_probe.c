#include "lauxlib.h"
#include "lualib.h"
#include <assert.h>
#include <stdio.h>
#ifdef REFERENCE_PROTO
#include "lstate.h"
#include "lapi.h"
static const Proto *prototype(lua_State *L) {
  return ((const LClosure *)lua_topointer(L, 1))->p;
}
static int constant(lua_State *L, int i) {
  const Proto *p = prototype(L);
  if (i < 0) return p->sizek;
  setobj2s(L, L->top.p, p->k + i);
  api_incr_top(L);
  return 1;
}
#else
extern int rs_test_constant(lua_State *, int);
#define constant rs_test_constant
#endif

#ifdef REFERENCE_PROTO
static long long absline(lua_State *L, int i) {
  const Proto *p = prototype(L);
  if (!p->abslineinfo) return -1;
  if (i < 0) return 2 * p->sizeabslineinfo;
  return i % 2 ? p->abslineinfo[i/2].line : p->abslineinfo[i/2].pc;
}
#else
extern long long rs_test_absline(const lua_State *, int);
#define absline rs_test_absline
#endif

static int listabslineinfo(lua_State *L) {
  luaL_argcheck(L, lua_isfunction(L, 1) && !lua_iscfunction(L, 1), 1, "Lua function expected");
  int n = (int)absline(L, -1);
  luaL_argcheck(L, n >= 0, 1, "function has no debug info");
  lua_createtable(L, n, 0);
  for (int i = 0; i < n; ++i) {
    lua_pushinteger(L, absline(L, i));
    lua_rawseti(L, -2, i + 1);
  }
  return 1;
}

static int calls;
static int listk(lua_State *L) {
  luaL_argcheck(L, lua_isfunction(L, 1) && !lua_iscfunction(L, 1), 1, "Lua function expected");
  int n = constant(L, -1);
  assert(n >= 0);
  lua_createtable(L, n, 0);
  for (int i = 0; i < n; ++i) {
    assert(constant(L, i) == 1);
    lua_rawseti(L, -2, i + 1);
  }
  calls++;
  return 1;
}

int main(int argc, char **argv) {
  lua_State *L = luaL_newstate();
  assert(L);
  luaL_openlibs(L);
  lua_newtable(L);
  lua_pushcfunction(L, listk);
  lua_setfield(L, -2, "listk");
  lua_pushcfunction(L, listabslineinfo);
  lua_setfield(L, -2, "listabslineinfo");
  lua_setglobal(L, "T");
  for (int i = 1; i < argc; ++i) {
    if (luaL_dofile(L, argv[i])) {
      fprintf(stderr, "%s\n", lua_tostring(L, -1));
      return 1;
    }
    assert(lua_gettop(L) == 0);
  }
#ifdef WHOLE_CODE
  assert(calls == 33);
#else
  assert(calls == 5);
#endif
  printf("T.listk %d\n", calls);
  lua_close(L);
}
