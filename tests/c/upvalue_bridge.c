/* Public C operations and debug.* must observe one cell, including while
 * its owning coroutine is suspended and after the cell has closed. */
#include "lua.h"
#include "lauxlib.h"
#include "lualib.h"
#include <assert.h>
#include <stdio.h>
#include <string.h>

static void run(lua_State *L, const char *source) {
  int top = lua_gettop(L);
  if (luaL_dostring(L, source) != LUA_OK)
    luaL_error(L, "%s", lua_tostring(L, -1));
  assert(lua_gettop(L) == top);
}

static void check(int mode) {
  lua_State *L = luaL_newstate();
  assert(L);
  luaL_openlibs(L);
  lua_gc(L, mode);
  run(L, "local a = {}\n"
         "left = function() return a end\n"
         "co = coroutine.create(function()\n"
         "  local b = {}\n"
         "  right = function() return b end\n"
         "  coroutine.yield()\n"
         "  assert(b == expected)\n"
         "end)\n"
         "assert(coroutine.resume(co))");
  lua_getglobal(L, "left");
  lua_getglobal(L, "right");
  assert(lua_upvalueid(L, 1, 1) != lua_upvalueid(L, 2, 1));
  lua_upvaluejoin(L, 1, 1, 2, 1);
  void *cell = lua_upvalueid(L, 1, 1);
  assert(cell && cell == lua_upvalueid(L, 2, 1));
  lua_gc(L, LUA_GCCOLLECT);
  lua_newtable(L);
  lua_pushvalue(L, -1);
  lua_setglobal(L, "expected");
  assert(!lua_setupvalue(L, 1, 2) && lua_gettop(L) == 3);
  assert(!lua_getupvalue(L, 1, 2) && lua_gettop(L) == 3);
  assert(strcmp(lua_setupvalue(L, 1, 1), "a") == 0);
  assert(lua_gettop(L) == 2);
  run(L, "assert(debug.upvalueid(left,1)==debug.upvalueid(right,1))\n"
         "assert(right()==expected and left()==expected)\n"
         "assert(coroutine.resume(co))\n"
         "co=nil; collectgarbage(); expected={}\n"
         "assert(debug.setupvalue(right,1,expected)=='b')\n"
         "collectgarbage(); assert(left()==expected)");
  assert(lua_upvalueid(L, 2, 1) == cell);
  assert(strcmp(lua_getupvalue(L, 1, 1), "a") == 0);
  lua_getglobal(L, "expected");
  assert(lua_rawequal(L, -1, -2));
  lua_close(L);
}

int main(void) {
  check(LUA_GCINC);
  check(LUA_GCGEN);
  puts("C and debug upvalues across suspension, close and GC OK");
  return 0;
}
