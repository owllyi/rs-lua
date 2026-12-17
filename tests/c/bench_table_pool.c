/* Standalone lua_Alloc experiment for tests/gc_short_tables.lua.
 * One pool per state. Only raw, freed storage survives, never Lua objects.
 * Compare with the same allocator and caching disabled. Lua's memory count
 * excludes cached bytes. The host must drain the pool after lua_close. */
#include "lauxlib.h"
#include "lualib.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

enum { CAPACITY = 1024 };
typedef struct {
  void *slots[CAPACITY];
  size_t size, used, peak, hits, requests, live;
  int enabled;
} Pool;

static void drain(Pool *pool) {
  while (pool->used) free(pool->slots[--pool->used]);
}

static void *allocate(void *ud, void *ptr, size_t old, size_t size) {
  Pool *pool = ud;
  if (!size) {
    if (!ptr) return NULL;
    pool->live--;
    /* On release the type is unavailable. Any same-size malloc block
     * has the required alignment and will be reinitialized by Lua. */
    if (pool->enabled && old == pool->size && pool->used < CAPACITY) {
      pool->slots[pool->used++] = ptr;
      if (pool->used > pool->peak) pool->peak = pool->used;
    } else {
      free(ptr);
    }
    return NULL;
  }
  int fresh = ptr == NULL;
  if (fresh && old == LUA_TTABLE) {
    if (!pool->size) pool->size = size;
    if (size == pool->size) {
      pool->requests++;
      if (pool->used) {
        pool->hits++;
        pool->live++;
        return pool->slots[--pool->used];
      }
    }
  }
  void *result = realloc(ptr, size);
  if (!result && pool->used) {
    drain(pool);
    result = realloc(ptr, size);
  }
  if (fresh && result) pool->live++;
  return result;
}

int main(int argc, char **argv) {
  if (argc != 4 || (strcmp(argv[1], "0") && strcmp(argv[1], "1"))) {
    fprintf(stderr, "usage: %s 0|1 incremental|generational empty|array|record\n", argv[0]);
    return 2;
  }
  Pool pool = {0};
  pool.enabled = argv[1][0] == '1';
  /* Fixed seed for repeatable local benchmarks on trusted inputs. */
  lua_State *L = lua_newstate(allocate, &pool, 150);
  if (!L) {
    drain(&pool);
    return 1;
  }
  luaL_openlibs(L);
  int status = luaL_loadfile(L, "tests/gc_short_tables.lua");
  if (status == LUA_OK) {
    lua_pushstring(L, argv[2]);
    lua_pushstring(L, argv[3]);
    status = lua_pcall(L, 2, 0, 0);
  }
  if (status != LUA_OK) {
    const char *msg = lua_tostring(L, -1);
    fprintf(stderr, "%s\n", msg ? msg : "benchmark failed");
  }
  lua_close(L);
  drain(&pool);
  printf("%zu %zu %zu\n", pool.hits, pool.requests, pool.peak * pool.size);
  return status != LUA_OK || pool.live != 0;
}
