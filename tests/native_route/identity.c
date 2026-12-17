/* A C caller can extract a built-in and call it without going through
 * the VM dispatcher. Errors must still raise through the enclosing guard. */
#include "lauxlib.h"
#include "lualib.h"
#include <assert.h>

static lua_CFunction current;
static int returned;

static int forward(lua_State *L) {
  int n = current(L);
  returned++;
  return n;
}

static void check(lua_State *L, const char *lib, const char *name,
                  lua_Integer input, lua_Integer expected) {
  lua_getglobal(L, lib);
  lua_getfield(L, -1, name);
  current = lua_tocfunction(L, -1);
  assert(current != NULL);
  lua_pushcfunction(L, current);
  assert(lua_rawequal(L, -1, -2));
  lua_settop(L, 0);

  returned = 0;
  lua_pushcfunction(L, forward);
  lua_newtable(L);
  assert(lua_pcall(L, 1, 1, 0) == LUA_ERRRUN);
  assert(returned == 0 && lua_type(L, -1) == LUA_TSTRING);
  lua_pop(L, 1);

  lua_pushcfunction(L, forward);
  lua_pushinteger(L, input);
  assert(lua_pcall(L, 1, 1, 0) == LUA_OK);
  assert(returned == 1);
  if (expected < 0) assert(lua_istable(L, -1));
  else assert(lua_isinteger(L, -1) && lua_tointeger(L, -1) == expected);
  lua_pop(L, 1);
}

int main(void) {
  lua_State *L = luaL_newstate();
  assert(L);
  luaL_openlibs(L);
  check(L, "math", "abs", -42, 42);
  check(L, "utf8", "len", 123, 3);
  check(L, "string", "len", 12345, 5);
  check(L, "table", "create", 2, -1);
  lua_close(L);
  return 0;
}
