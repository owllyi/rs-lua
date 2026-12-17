/* Compare Lua 5.5.1's choice among valid array borders. Use the same
 * state seed on each engine when probing keys beyond the array part. */
#include "alloc.h"
#include "lauxlib.h"
#include <inttypes.h>
#include <stdio.h>

static void write_key(lua_State *L, lua_Integer key, int present) {
  if (present) lua_pushinteger(L, key);
  else lua_pushnil(L);
  lua_rawseti(L, 1, key);
}

static void observe(lua_State *L) {
  lua_Unsigned n = lua_rawlen(L, 1);
  assert(n <= (lua_Unsigned)LUA_MAXINTEGER);
  assert(luaL_len(L, 1) == (lua_Integer)n);
  if (n) {
    assert(lua_rawgeti(L, 1, (lua_Integer)n) == LUA_TNUMBER);
    lua_pop(L, 1);
  }
  if (n != (lua_Unsigned)LUA_MAXINTEGER) {
    assert(lua_rawgeti(L, 1, (lua_Integer)n + 1) == LUA_TNIL);
    lua_pop(L, 1);
  }
  assert(lua_gettop(L) == 1);
  printf(" %" PRIu64, (uint64_t)n);
}

static void arrays(lua_State *L) {
  for (int n = 0; n <= 10; ++n) {
    for (int mask = 0; mask < (1 << n); ++mask) {
      if (mask % 32 == 0) lua_gc(L, LUA_GCCOLLECT);
      lua_createtable(L, n, 0);
      for (int i = 1; i <= n; ++i) write_key(L, i, (mask >> (i - 1)) & 1);
      printf("array %d %d", n, mask);
      observe(L);
      for (int i = 1; i <= n; ++i) {
        write_key(L, i, 1);
        observe(L);
      }
      for (int i = 1; i <= n; ++i) {
        write_key(L, i, 0);
        observe(L);
      }
      puts("");
      lua_pop(L, 1);
    }
  }
}

static void mixed(lua_State *L, unsigned seed) {
  const int sizes[] = {0, 1, 2, 3, 7, 16, 31, 63, 257};
  for (size_t j = 0; j < sizeof sizes / sizeof sizes[0]; ++j) {
    int n = sizes[j];
    lua_createtable(L, n, 256);
    for (int i = 1; i <= n; ++i) write_key(L, i, 1);
    printf("mixed %u %d", seed, n);
    observe(L);
    for (int i = 1; i <= 128; ++i) {
      write_key(L, n+i, i % 7 != 4);
      observe(L);
    }
    for (int i = 1; i <= 128; ++i) {
      write_key(L, n+i, 1);
      observe(L);
    }
    lua_gc(L, LUA_GCCOLLECT);
    for (int i = n+128; i > 0; i -= 3) {
      write_key(L, i, 0);
      observe(L);
    }
    puts("");
    lua_pop(L, 1);
  }
}

/* Interleave growth, deletion and reinsertion with length reads. Sample
 * both integer-only tables and mixed integer/string records. */
static unsigned step(unsigned *state) {
  unsigned r = *state;
  r ^= r << 13;
  r ^= r >> 17;
  r ^= r << 5;
  return *state = r;
}

static void edits(unsigned seed) {
  Ledger mem = {0};
  lua_State *L = lua_newstate(tracked_alloc, &mem, seed);
  assert(L);
  unsigned random = seed;
  for (int shape = 0; shape < 10; ++shape) {
    lua_createtable(L, shape % 3 ? shape * 2 : 0, shape % 2 ? 8 : 0);
    printf("edits %u %d", seed, shape);
    for (int i = 0; i < 200; ++i) {
      unsigned key = step(&random) % 64 + 1;
      int present = step(&random) % 3 != 0;
      if (shape > 4 && (step(&random) & 1)) {
        char field[32];
        snprintf(field, sizeof field, "field_%u", key);
        lua_pushstring(L, field);
        if (present) lua_pushinteger(L, 123);
        else lua_pushnil(L);
        lua_rawset(L, 1);
      } else {
        write_key(L, key, present);
      }
      observe(L);
    }
    puts("");
    lua_pop(L, 1);
    lua_gc(L, LUA_GCCOLLECT);
  }
  lua_close(L);
  assert(!mem.live && !mem.bytes);
}

int main(void) {
  for (unsigned seed = 1; seed <= 100; ++seed) edits(seed);
  const unsigned seeds[] = {0, 1, 17, 2026, 0xffffffffu};
  for (size_t i = 0; i < sizeof seeds / sizeof seeds[0]; ++i) {
    Ledger mem = {0};
    lua_State *L = lua_newstate(tracked_alloc, &mem, seeds[i]);
    assert(L);
    if (!i) arrays(L);
    mixed(L, seeds[i]);
    lua_close(L);
    assert(!mem.live && !mem.bytes);
  }
}
