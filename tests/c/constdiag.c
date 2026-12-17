/* Compare compile-time diagnostics to Lua 5.5.1. No chunks are run. */
#include "lua.h"
#include "lauxlib.h"
#include <assert.h>
#include <stdio.h>
#include <string.h>

static void check(lua_State *L, const char *src, int status, const char *message) {
  int rc = luaL_loadbufferx(L, src, strlen(src), "=diag", "t");
  assert(lua_gettop(L) == 1);
  const char *got = lua_tostring(L, -1);
  if (rc != status || (message && (!got || strcmp(got, message) != 0))) {
    fprintf(stderr, "%s\n  expected %d %s\n  got %d %s\n", src, status,
            message ? message : "", rc, got ? got : "");
    assert(0);
  }
  assert(status != LUA_OK || lua_isfunction(L, -1));
  lua_pop(L, 1);
}

#define CONST_ERROR(src, line, var) \
  check(L, src, LUA_ERRSYNTAX, "diag:" #line ": attempt to assign to const variable '" var "'")

int main(void) {
  lua_State *L = luaL_newstate();
  assert(L);
  CONST_ERROR("return function (... t) t = 10 end", 1, "t");
  CONST_ERROR("local function foo (...extra)\n return function (...) extra = nil end\nend", 2, "extra");
  CONST_ERROR("local function aux (... _ENV)\n global <const> a\n a = 10\nend", 3, "a");
  CONST_ERROR("local k <const> = 1\nk = 2", 2, "k");
  CONST_ERROR("local t <const> = {}\nt =\n {9}", 2, "t");
  CONST_ERROR("local a <const>, b <const> = {}, {}\na, b = 1, 2", 2, "a");
  CONST_ERROR("local v <close> = nil\nv = false", 2, "v");
  CONST_ERROR("for i=1,2 do\n i = 0\nend", 2, "i");
  CONST_ERROR("global <const> *\nfunction foo() end", 2, "foo");
  CONST_ERROR("local k <const> = 1\nreturn function() k = 2 end", 2, "k");
  check(L, "global <const> *\na.x = 1\nfunction a:y() end", LUA_OK, NULL);
  check(L, "local t <const> = {}\nt[1] = 2\nfunction t.foo() end", LUA_OK, NULL);
  check(L, "return function (... t) t[1] = 10 end", LUA_OK, NULL);
  check(L, "local =", LUA_ERRSYNTAX, "diag:1: <name> expected near '='");
  check(L, "local", LUA_ERRSYNTAX, "diag:1: <name> expected near <eof>");
  char deep[256];
  memcpy(deep, "return ", 7);
  memset(deep + 7, '(', sizeof deep - 8);
  deep[sizeof deep - 1] = 0;
  check(L, deep, LUA_ERRRUN, "C stack overflow");
  lua_close(L);
  puts("const diagnostic names, line numbers, field writes and stack status OK");
}
