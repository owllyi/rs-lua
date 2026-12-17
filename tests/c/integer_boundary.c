#include "lua.h"
#include "lauxlib.h"
#include <assert.h>
#include <stdio.h>
#include <time.h>
#include <math.h>

static void check(lua_State *L, int index, lua_Integer expected, int valid) {
  int top = lua_gettop(L);
  int ok;
  assert(lua_tointegerx(L, index, &ok) == expected && ok == valid);
  assert(lua_tointegerx(L, index, NULL) == expected && lua_gettop(L) == top);
}

static void number(lua_State *L, int idx, lua_Number expected, int valid, int integer) {
  int top = lua_gettop(L), ok;
  lua_Number x = lua_tonumberx(L, idx, &ok);
  assert(ok == valid && lua_isnumber(L, idx) == valid);
  assert(lua_isinteger(L, idx) == integer);
  assert(x == expected && signbit(x) == signbit(expected));
  assert(lua_tonumberx(L, idx, NULL) == expected && lua_gettop(L) == top);
}

static int closure(lua_State *L) {
  check(L, lua_upvalueindex(1), 19, 1);
  check(L, lua_upvalueindex(2), 0, 0);
  number(L, lua_upvalueindex(1), 19, 1, 0);
  number(L, lua_upvalueindex(2), 0, 0, 0);
  number(L, lua_upvalueindex(3), 23, 1, 1);
  number(L, lua_upvalueindex(4), -0.0, 1, 0);
  number(L, LUA_REGISTRYINDEX, 0, 0, 0);
  return 0;
}

int main(int argc, char **argv) {
  (void)argv;
  lua_State *L = luaL_newstate();
  assert(L);
  lua_pushinteger(L, LUA_MININTEGER);
  check(L, 1, LUA_MININTEGER, 1);
  lua_pushinteger(L, LUA_MAXINTEGER);
  check(L, -1, LUA_MAXINTEGER, 1);
  lua_pushnumber(L, 0.0);
  check(L, -1, 0, 1);
  lua_pushnumber(L, 0.5);
  check(L, -1, 0, 0);
  lua_pushnumber(L, 0x1p63);
  check(L, -1, 0, 0);
  lua_pushliteral(L, "19");
  check(L, -1, 19, 1);
  assert(lua_type(L, -1) == LUA_TSTRING);
  lua_pushboolean(L, 1);
  lua_pushinteger(L, 23);
  lua_pushnumber(L, -0.0);
  number(L, -1, -0.0, 1, 0);
  number(L, -2, 23, 1, 1);
  number(L, 1, (lua_Number)LUA_MININTEGER, 1, 1);
  number(L, 2, (lua_Number)LUA_MAXINTEGER, 1, 1);
  number(L, 4, 0.5, 1, 0);
  number(L, lua_gettop(L) + 1, 0, 0, 0);
  lua_pushcclosure(L, closure, 4);
  lua_call(L, 0, 0);
  lua_pushlstring(L, "1\0002", 3);
  check(L, -1, 0, 0);
  check(L, lua_gettop(L)+1, 0, 0);
  lua_settop(L, 0);
  lua_pushinteger(L, 7);
  lua_pushnumber(L, 8.0);
  lua_pushliteral(L, "9");
  if (argc > 1) {
    for (int idx = 1; idx <= 3; idx++) {
      lua_Integer sum = 0;
      clock_t start = clock();
      for (int i = 0; i < 1000000; i++) {
        int ok;
        lua_Integer value = lua_tointegerx(L, idx, &ok);
        sum += value + ok;
      }
      clock_t elapsed = clock() - start;
      assert(sum == (idx + 7) * 1000000);
      printf("%d %.9f\n", idx, (double)elapsed / CLOCKS_PER_SEC);
    }
  }
  lua_close(L);
  return 0;
}
