/* The callback can change the next callee, move the stack, change the
 * return type or suspend on a later iteration of the same CALL site. */
#include "lua.h"
#include "lauxlib.h"
#include "lualib.h"
#include <assert.h>
#include <stdio.h>

static int hooks, returns;

static void returning(lua_State *T, lua_Debug *ar) {
  assert(ar->event == LUA_HOOKRET && lua_getinfo(T, "Sr", ar));
  assert(ar->ntransfer == 3);
  assert(ar->what[0] == (returns ? 'L' : 'C'));
  ++returns;
}

static void once(lua_State *T, lua_Debug *ar) {
  assert(ar->event == LUA_HOOKCOUNT);
  lua_sethook(T, NULL, 0, 0);
  ++hooks;
}

static int step(lua_State *T) {
  int index = (int)luaL_checkinteger(T, 1);
  if (index != 4) return 1;
  lua_Debug ar;
  assert(lua_getstack(T, 1, &ar) && lua_getinfo(T, "Sl", &ar));
  assert(ar.currentline > 0);
  assert(lua_checkstack(T, 8192));
  lua_gc(T, LUA_GCCOLLECT);
  assert(lua_gettop(T) == 1 && lua_tointeger(T, 1) == index);
  lua_getglobal(T, "action");
  int action = (int)lua_tointeger(T, -1);
  lua_pop(T, 1);
  switch (action) {
    case 1: lua_sethook(T, once, LUA_MASKCOUNT, 1); break;
    case 2: return lua_yield(T, 1);
    case 3: lua_getglobal(T, "token"); return lua_error(T);
    case 4: lua_pushnumber(T, 4.5); break;
    case 5: lua_getglobal(T, "operand"); break;
    case 6: lua_getglobal(T, "replace"); lua_call(T, 0, 0); break;
    case 7:
      lua_sethook(T, returning, LUA_MASKRET, 0);
      lua_pushnil(T);
      lua_pushinteger(T, 444);
      return 3;
  }
  return 1;
}

int main(void) {
  lua_State *L = luaL_newstate();
  assert(L);
  luaL_openlibs(L);
  lua_register(L, "step", step);
  if (luaL_dofile(L, "tests/host_loop.lua") != LUA_OK) {
    fprintf(stderr, "%s\n", lua_tostring(L, -1));
    return 1;
  }
  assert(hooks == 6 && returns == 2);
  lua_close(L);
  puts("host loop stack, hooks, replacement, error and yield OK");
}
