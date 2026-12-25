/* Long strings bypass interning. A rooted cache hit survives an atomic phase. */
#include "lauxlib.h"
#include <stdio.h>
#include <string.h>

int main(void) {
  char key[121];
  memset(key, 'x', sizeof(key)-1);
  key[sizeof(key)-1] = 0;
  for (int gen = 0; gen <= 1; ++gen) {
    lua_State *L = luaL_newstate();
    if (!L) return 1;
    lua_gc(L, gen ? LUA_GCGEN : LUA_GCINC);
    const char *a = lua_pushstring(L, key);
    lua_gc(L, LUA_GCCOLLECT);
    const char *b = lua_pushstring(L, key);
    printf("mode %d live %d\n", gen, a == b);
    if (a != b) return 2;
    key[0] = 'z';
    const char *c = lua_pushstring(L, key);
    if (a == c || strcmp(c, key)) return 3;
    key[0] = 'x';
    if (lua_pushstring(L, key) != a) return 4;
    lua_settop(L, 0);
    lua_gc(L, LUA_GCCOLLECT);
    if (strcmp(lua_pushstring(L, key), key)) return 5;
    lua_close(L);
  }
  return 0;
}
