/* The language does not specify next order. Compare physical positions
 * only for identical VM seeds and keys that don't depend on addresses. */
#include "alloc.h"
#include <math.h>
#include <stdio.h>
#include <stdint.h>
static void key(lua_State *L, int i) {
  static const double fractions[] = {
    0.5, -0.5, 1.25, -1.25, 2.75, -3.125,
    0x1.23456789abcdep-300, -0x1.fffffffffffffp-1023,
    0x1p-1074, -0x1p-1074, 0x1p+63, -0x1p+64, 0x1.fffffffffffffp+1023,
    INFINITY, -INFINITY
  };
  if (i < 2) lua_pushboolean(L, i);
  else if (i <= 16) lua_pushnumber(L, fractions[i - 2]);
  else if (i == 17) lua_pushlightuserdata(L, NULL);
  else if (i <= 40) lua_pushinteger(L, (18 - i) * 101);
  else if (i <= 70) {
    char name[32];
    snprintf(name, sizeof name, "field_%d", i);
    lua_pushstring(L, name);
  } else lua_pushnumber(L, (i & 1 ? i : -i) + 0.375);
}

static void check(lua_State *L, int step, int size) {
  printf(" %d:", step);
  int count = 0;
  lua_pushnil(L);
  while (lua_next(L, 1)) {
    assert(lua_isinteger(L, -1));
    printf(" %d", (int)lua_tointeger(L, -1));
    ++count;
    lua_pop(L, 1);
  }
  assert(count == size);
}
/* Cover every finite binary64 exponent. A distinct magnitude in each
 * binade avoids rounding two inputs to the same key at the tiny end. */
static void exponents(lua_State *L) {
  uint32_t bits = 99;
  lua_createtable(L, 0, 4096);
  for (int e = -1074; e <= 1023; ++e) {
    bits = bits * 1664525u + 1013904223u;
    double m = e < -1022 ? 1.0 : 1.0 + ldexp((double)bits, -33);
    lua_pushnumber(L, ldexp(e % 2 ? -m : m, e));
    lua_pushinteger(L, e);
    lua_rawset(L, 1);
  }
  check(L, 99, 2098);
  puts("");
  lua_pop(L, 1);
}

/* A collected key can still identify the position passed to next after
 * deletion. It must not be dereferenced or revived by another insertion. */
static void remove_all(lua_State *L) {
  lua_pushnil(L);
  int count = 0;
  while (lua_next(L, 1)) {
    ++count;
    lua_pop(L, 1);
    lua_pushvalue(L, -1);
    lua_pushnil(L);
    lua_rawset(L, 1);
    if (count % 5 == 0) lua_gc(L, LUA_GCCOLLECT);
  }
  assert(count == 97);
  lua_pushnil(L);
  assert(!lua_next(L, 1));
}

int main(void) {
  const unsigned seeds[] = {0, 1, 17, 2026, 0xffffffffu};
  const int sizes[] = {0, 4, 16, 128};
  for (size_t i = 0; i < sizeof seeds / sizeof seeds[0]; ++i) {
    Ledger mem = {0};
    lua_State *L = lua_newstate(tracked_alloc, &mem, seeds[i]);
    assert(L);
    for (size_t j = 0; j < sizeof sizes / sizeof sizes[0]; ++j) {
      for (int dir = 0; dir < 3; ++dir) {
        lua_createtable(L, 0, sizes[j]);
        printf("%u %d %d", seeds[i], sizes[j], dir);
        for (int k = 0; k < 97; ++k) {
          int id = dir == 0 ? k : dir == 1 ? 96 - k : (k * 43) % 97;
          key(L, id);
          lua_pushinteger(L, id);
          lua_rawset(L, 1);
          if (k < 4 || k % 12 == 0) check(L, k, k + 1);
        }
        int n = 97;
        for (int id = 0; id < 97; id += 3) {
          key(L, id);
          lua_pushnil(L);
          lua_rawset(L, 1);
          --n;
        }
        lua_gc(L, LUA_GCCOLLECT);
        check(L, 97, n);
        for (int id = 0; id < 97; ++id) {
          key(L, id);
          if (id % 3) {
            assert(lua_rawget(L, 1) == LUA_TNUMBER && lua_tointeger(L, -1) == id);
          } else {
            assert(lua_rawget(L, 1) == LUA_TNIL);
            key(L, id);
            lua_pushinteger(L, id);
            lua_rawset(L, 1);
          }
          lua_pop(L, 1);
        }
        check(L, 98, 97);
        remove_all(L);
        puts("");
        lua_pop(L, 1);
        lua_gc(L, LUA_GCCOLLECT);
      }
    }
    if (!i) exponents(L);
    lua_close(L);
    assert(!mem.live && !mem.bytes);
  }
}
