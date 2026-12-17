/* Check the C-visible argument and result slots of error/assert, including
 * calls made by xpcall and failures left on an unprotected coroutine. */
#include "alloc.h"
#include "lauxlib.h"
#include "lualib.h"
#include <stdio.h>

static const struct { const char *fn, *args; int prefixed; } cases[] = {
  {"error", "", 0},
  {"error", "nil", 0},
  {"error", "nil, 0, 77", 0},
  {"error", "false, 1", 0},
  {"error", "42, 3", 0},
  {"error", "token, 1, 99", 0},
  {"error", "'message'", 1},
  {"error", "'message', 0, 'discarded'", 0},
  {"error", "'message', -1", 0},
  {"error", "'message', 1", 1},
  {"error", "'message', 88", 1},
  {"error", "'a\\0b', 1", 1},
  {"assert", "false", 1},
  {"assert", "false, nil, 7", 0},
  {"assert", "nil, false", 0},
  {"assert", "false, token, 'discarded'", 0},
  {"assert", "nil, 'bad', 42", 1},
};
static int prefixed, handled;

static void value(lua_State *T, int index) {
  switch (lua_type(T, index)) {
    case LUA_TNUMBER:
      printf(" %lld", (long long)lua_tointeger(T, index));
      break;
    case LUA_TSTRING: {
      size_t n;
      const char *bytes = lua_tolstring(T, index, &n);
      putchar(' ');
      for (size_t i = 0; i < n; ++i) printf("%02x", (unsigned char)bytes[i]);
      break;
    }
    case LUA_TBOOLEAN: fputs(lua_toboolean(T, index) ? " true" : " false", stdout); break;
    case LUA_TTABLE:
      lua_getglobal(T, "token");
      assert(lua_rawequal(T, index < 0 ? index - 1 : index, -1));
      lua_pop(T, 1);
      fputs(" token", stdout);
      break;
    default: printf(" %s", lua_typename(T, lua_type(T, index)));
  }
}

static int handler(lua_State *T) {
  assert(++handled == 1 && lua_gettop(T) == 1);
  assert(lua_checkstack(T, 4096));
  fputs(" handler", stdout);
  value(T, 1);
  lua_Debug ar;
  for (int d = 1; d <= 3 && lua_getstack(T, d, &ar); ++d) {
    assert(lua_getinfo(T, "Sln", &ar));
    printf(" | %s/%s@%d", ar.what, ar.name ? ar.name : "-", ar.currentline);
    if (d > 1 && !strcmp(ar.what, "main")) break;
    for (int k = 1; k <= 8; ++k) {
      const char *name = lua_getlocal(T, &ar, k);
      if (d == 1) assert(!!name == (k <= prefixed));
      if (!name) break;
      if (!strcmp(name, "(C temporary)")) value(T, -1);
      lua_pop(T, 1);
    }
  }
  assert(lua_gettop(T) == 1);
  return 1;
}

static void run(lua_State *L, size_t i, int mode) {
  const char *fn = cases[i].fn, *args = cases[i].args;
  char code[512];
  if (mode < 2)
    snprintf(code, sizeof(code), "%s(%s)", fn, args);
  else if (mode == 2)
    snprintf(code, sizeof(code), "return xpcall(%s, handler%s%s)", fn, *args ? ", " : "", args);
  else
    snprintf(code, sizeof(code),
             "local function call(...)\n %s(...)\nend\nreturn xpcall(call, handler%s%s)",
             fn, *args ? ", " : "", args);
  lua_State *T = lua_newthread(L);
  if (mode == 1) lua_pushcfunction(T, handler);
  assert(luaL_loadbufferx(T, code, strlen(code), "=callsite", "t") == LUA_OK);
  handled = 0;
  prefixed = cases[i].prefixed;
  printf("%d/%zu", mode, i);
  int n = 0;
  int rc = mode == 1 ? lua_pcall(T, 0, 0, 1) :
           mode == 4 ? lua_pcall(T, 0, LUA_MULTRET, 0) : lua_resume(T, L, 0, &n);
  assert(handled == (mode != 0));
  if (mode < 2) {
    assert(rc == LUA_ERRRUN);
    if (mode == 0) {
      assert(n == 2 + prefixed && n == lua_gettop(T) && lua_rawequal(T, -1, -2));
      lua_Debug ar;
      assert(lua_getstack(T, 0, &ar));
      assert(lua_getlocal(T, &ar, n) && lua_rawequal(T, -1, -2));
      lua_pop(T, 1);
      assert(!lua_getlocal(T, &ar, n + 1));
    } else assert(lua_gettop(T) == 2);
  } else {
    assert(rc == LUA_OK && lua_gettop(T) == 2 && lua_type(T, 1) == LUA_TBOOLEAN);
    assert(!lua_toboolean(T, 1));
  }
  printf(" => %d/%d", rc, n);
  for (int j = 1; j <= lua_gettop(T); ++j) value(T, j);
  putchar('\n');
  lua_pop(L, 1);
  lua_gc(L, LUA_GCCOLLECT);
}

/* The failed function and its arguments remain below both error
 * copies when the first invocation fails before entering a frame. */
static void bad_entry(lua_State *L, int depth, int nargs) {
  lua_State *T = lua_newthread(L);
  lua_newtable(T);
  const void *object = lua_topointer(T, 1);
  if (depth) {
    lua_newtable(T);
    lua_pushinteger(T, 37);
    lua_setfield(T, 2, "__call");
    lua_setmetatable(T, 1);
  }
  for (int i = 1; i <= nargs; ++i) lua_pushinteger(T, i);
  int n = -1;
  assert(lua_resume(T, L, nargs, &n) == LUA_ERRRUN);
  assert(n == nargs + depth + 3 && lua_gettop(T) == n);
  assert(lua_type(T, -1) == LUA_TSTRING && lua_rawequal(T, -1, -2));
  printf("bad entry %d/%d => %d %s\n", depth, nargs, n, lua_tostring(T, -1));
  lua_xmove(T, L, 1);
  lua_gc(L, LUA_GCCOLLECT);
  if (depth) assert(lua_tointeger(T, 1) == 37);
  assert(lua_topointer(T, 1 + depth) == object);
  for (int i = 1; i <= nargs; ++i)
    assert(lua_tointeger(T, i + 1 + depth) == i);
  assert(lua_closethread(T, L) == LUA_ERRRUN && lua_gettop(T) == 1);
  lua_xmove(T, L, 1);
  assert(lua_rawequal(L, -1, -2));
  lua_pop(L, 3);
}

int main(void) {
  Ledger ledger = {0};
  lua_State *L = lua_newstate(tracked_alloc, &ledger, 107);
  assert(L);
  luaL_openselectedlibs(L, LUA_GLIBK, 0);
  lua_register(L, "handler", handler);
  lua_newtable(L);
  lua_setglobal(L, "token");
  for (int mode = 0; mode < 5; ++mode)
    for (size_t i = 0; i < sizeof(cases)/sizeof(cases[0]); ++i)
      run(L, i, mode);
  for (int depth = 0; depth <= 1; ++depth)
    for (int nargs = 0; nargs <= 3; ++nargs)
      bad_entry(L, depth, nargs);
  lua_close(L);
  assert(!ledger.live && !ledger.bytes);
  return 0;
}
