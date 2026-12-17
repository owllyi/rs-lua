/* CPU time per batch. Link separately to each static library, without LTO. */
#include "lua.h"
#include "lauxlib.h"
#include <assert.h>
#include <stdio.h>
#include <time.h>

int main(void) {
  const int count = 5000000;
  lua_State *L = luaL_newstate();
  assert(L);
  const char *expected = lua_pushlstring(L, "A\0BC", 4);
  size_t total = 0;
  clock_t begin = clock();
  for (int i = 0; i < count; i++) {
    size_t n;
    const char *p = lua_tolstring(L, -1, &n);
    total += n + (p == expected);
  }
  double read_time = (double)(clock() - begin) / CLOCKS_PER_SEC;
  assert(total == (size_t)count * 5);
  total = 0;
  begin = clock();
  for (int i = 0; i < count; i++) total += lua_rawlen(L, 1);
  double len_time = (double)(clock() - begin) / CLOCKS_PER_SEC;
  assert(total == (size_t)count * 4);
  printf("%.9f %.9f\n", read_time, len_time);
  lua_close(L);
}
