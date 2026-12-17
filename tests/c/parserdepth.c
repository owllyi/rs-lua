/* Test the parser's C-call budget without ever running a compiled chunk. */
#include "lauxlib.h"
#include "lua.h"
#include <stdio.h>
#include <string.h>

static char text[8192];
static int expected, total, passed;

static void load(lua_State *L, int depth);

static int callback(lua_State *L) {
  load(L, (int)lua_tointeger(L, 1));
  return 0;
}

static void load(lua_State *L, int depth) {
  int base = lua_gettop(L);
  if (depth > 0) {
    lua_pushcfunction(L, callback);
    lua_pushinteger(L, depth - 1);
    if (lua_pcall(L, 1, 0, 0) || lua_gettop(L) != base)
      fprintf(stderr, "unexpected callback failure at depth %d\n", depth);
    return;
  }
  int status = luaL_loadbufferx(L, text, strlen(text), "=depth", "t");
  int ok = status == expected && lua_gettop(L) == base + 1 &&
    (expected == LUA_OK ? lua_isfunction(L, -1)
      : lua_type(L, -1) == LUA_TSTRING && !strcmp(lua_tostring(L, -1), "C stack overflow"));
  if (ok) passed++;
  else fprintf(stderr, "case %d: got %d, expected %d\n", total, status, expected);
  lua_settop(L, base);
}

static void check(lua_State *L, const char *head, const char *open,
                  const char *body, const char *close, int n, int levels) {
  /* All calls below build at most 200 small, fixed-size source fragments. */
  strcpy(text, head);
  for (int i = 0; i < n; i++) strcat(text, open);
  strcat(text, body);
  for (int i = 0; i < n; i++) strcat(text, close);
  for (int depth = 0; depth <= 3; depth++) {
    expected = levels + depth >= 200 ? LUA_ERRRUN : LUA_OK;
    total++;
    load(L, depth);
  }
}

int main(void) {
  lua_State *L = luaL_newstate();
  if (!L) return 2;
  for (int n = 193; n <= 200; n++) {
    check(L, "local x\n", "do ", "x=1", " end", n, n + 2);
    check(L, "local x\n", "local function f()\n", "return x", " end", n, n + 2);
    check(L, "return ", "(", "1", ")", n, n + 2);
  }
  for (int n = 95; n <= 100; n++)
    check(L, "local x\n", "return function()\n", "return x", " end", n, 2 * n + 2);
  lua_close(L);
  printf("%d/%d text loads at 0..3 native call levels\n", passed, total);
  return passed != total;
}
