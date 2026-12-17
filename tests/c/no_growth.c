/* Public behavior from api.lua:1320-1348. Private capacities are not exposed. */
#include "lauxlib.h"
#include "lualib.h"
#include <assert.h>
#include <stdlib.h>
#include <string.h>

typedef struct { int frozen, blocks; } Budget;

static void *allocate(void *ud, void *p, size_t old, size_t n) {
  Budget *b = (Budget *)ud;
  if (!n) {
    if (p) --b->blocks;
    free(p);
    return NULL;
  }
  if (b->frozen) return p && n <= old ? p : NULL;
  int fresh = !p;
  void *out = realloc(p, n);
  if (out && fresh) ++b->blocks;
  return out;
}

int main(void) {
  Budget b = {0, 0};
  lua_State *L = lua_newstate(allocate, &b, 121);
  assert(L);
  luaL_openselectedlibs(L, LUA_GLIBK | LUA_LOADLIBK, 0);
  assert(luaL_dostring(L,
    "assert(string==nil) local a={} for i=1,1000 do a[i]='i'..i end "
    "local function foo(n) if n>0 then foo(n-1) end end foo(180) "
    "return function() collectgarbage() return 'ok' end") == LUA_OK);
  int before = b.blocks;
  b.frozen = 1;
  int status = lua_pcall(L, 0, 1, 0);
  b.frozen = 0;
  assert(status == LUA_OK && b.blocks < before);
  assert(lua_gettop(L) == 1 && lua_isstring(L, 1) && !strcmp(lua_tostring(L, 1), "ok"));
  assert(luaL_dostring(L, "local t={} for i=1,1000 do t[i]=i end assert(t[1000]==1000)") == LUA_OK);
  lua_close(L);
  assert(b.blocks == 0);
  return 0;
}
