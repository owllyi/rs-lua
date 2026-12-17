#include "lua.h"
#include "lauxlib.h"
#include <assert.h>
#include <string.h>

static const char binary[] = "a\0b\xff";

static void verify(lua_State *L, int idx, const char *bytes, size_t size) {
  int top = lua_gettop(L);
  size_t n;
  const char *p = lua_tolstring(L, idx, &n);
  assert(p && n == size && !memcmp(p, bytes, size) && p[size] == 0);
  assert(lua_rawlen(L, idx) == size);
  assert(lua_checkstack(L, 2048));
  lua_gc(L, LUA_GCCOLLECT);
  assert(lua_tolstring(L, idx, NULL) == p);
  assert(lua_gettop(L) == top);
}

static int check_upvalues(lua_State *L) {
  verify(L, lua_upvalueindex(1), binary, sizeof(binary)-1);
  verify(L, lua_upvalueindex(2), "-42", 3);
  assert(lua_type(L, lua_upvalueindex(2)) == LUA_TSTRING);
  return 0;
}

int main(void) {
  lua_State *L = luaL_newstate();
  assert(L);
  for (int i = 0; i < 2; i++) {
    lua_gc(L, i ? LUA_GCGEN : LUA_GCINC);
    assert(lua_pushlstring(L, NULL, 0));
    verify(L, -1, "", 0);
    lua_pushboolean(L, 0);
    size_t n = 123;
    assert(!lua_tolstring(L, -1, &n) && n == 0);
    lua_pop(L, 1);
    lua_pushexternalstring(L, binary, sizeof(binary)-1, NULL, NULL);
    verify(L, 2, binary, sizeof(binary)-1);
    lua_pushinteger(L, -42);
    lua_pushcclosure(L, check_upvalues, 2);
    lua_call(L, 0, 0);
    const char *p = lua_pushfstring(L, "%s%c%d", "a", 0, 42);
    assert(p && p == lua_tostring(L, -1));
    verify(L, -1, "a\00042", 4);
    lua_settop(L, 0);
  }
  lua_close(L);
  return 0;
}
