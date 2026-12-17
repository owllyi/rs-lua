#define _POSIX_C_SOURCE 200809L
#include "lauxlib.h"
#include "lualib.h"
#include <assert.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

#ifdef MODULE
#include "bench_steps.h"
/* The exact same shared object is loaded by both VMs. */
static int empty(lua_State *L) { (void)L; return 0; }
static int integer(lua_State *L) {
  lua_pushinteger(L, luaL_checkinteger(L, 1) + 1);
  return 1;
}
static int multi(lua_State *L) {
  lua_Integer x = luaL_checkinteger(L, 1);
  lua_pushinteger(L, x);
  lua_pushinteger(L, x + 1);
  lua_pushinteger(L, x + 2);
  return 3;
}
static int text(lua_State *L) {
  size_t n;
  luaL_checktype(L, 1, LUA_TSTRING);
  const char *s = lua_tolstring(L, 1, &n);
  lua_pushlstring(L, s, n);
  return 1;
}
static int table(lua_State *L) {
  luaL_checktype(L, 1, LUA_TTABLE);
  lua_pushvalue(L, 1);
  return 1;
}
int luaopen_bench(lua_State *L) {
  static const luaL_Reg f[] = {
    {"empty", empty}, {"integer", integer}, {"multi", multi},
    {"text", text}, {"table", table}, {"steps", start}, {NULL, NULL}
  };
  luaL_newlib(L, f);
  return 1;
}
#else
uint64_t bench_clock(void) {
  struct timespec t;
  int status = clock_gettime(CLOCK_THREAD_CPUTIME_ID, &t);
  assert(status == 0);
  return (uint64_t)t.tv_sec * 1000000000 + t.tv_nsec;
}

static int64_t used(lua_State *L) {
  return 1024LL * lua_gc(L, LUA_GCCOUNT) + lua_gc(L, LUA_GCCOUNTB);
}

static void checked(lua_State *L, int rc) {
  if (rc != LUA_OK) {
    fprintf(stderr, "Lua error: %s\n", lua_tostring(L, -1));
    exit(1);
  }
}

static int64_t read_int(lua_State *L, int i) {
  int ok;
  lua_Integer x = lua_tointegerx(L, i, &ok);
  assert(ok);
  return x;
}

/* Stack roots at indices 1 (compiled function), 2 (table or callback).
 * Protected entry per host call. No lookups or compilation in the loop. */
static int64_t batch(lua_State *L, int kind, int n, int callback) {
  if (callback) {
    lua_pushvalue(L, 1);
    lua_pushvalue(L, 2);
    lua_pushinteger(L, n);
    lua_pushvalue(L, 3);
    checked(L, lua_pcall(L, 3, 1, 0));
    int64_t value = read_int(L, -1);
    lua_pop(L, 1);
    return value;
  }
  int64_t sum = 0;
  switch (kind) {
    case 0:
      for (int i = 1; i <= n; ++i) {
        lua_pushvalue(L, 1);
        checked(L, lua_pcall(L, 0, LUA_MULTRET, 0));
        ++sum;
        lua_settop(L, 2);
      }
      break;
    case 1:
      for (int i = 1; i <= n; ++i) {
        lua_pushvalue(L, 1);
        lua_pushinteger(L, i);
        checked(L, lua_pcall(L, 1, LUA_MULTRET, 0));
        sum += read_int(L, 3);
        lua_settop(L, 2);
      }
      break;
    case 2:
      for (int i = 1; i <= n; ++i) {
        lua_pushvalue(L, 1);
        lua_pushinteger(L, i);
        checked(L, lua_pcall(L, 1, LUA_MULTRET, 0));
        sum += read_int(L, 3) + read_int(L, 4) + read_int(L, 5);
        lua_settop(L, 2);
      }
      break;
    case 3:
      for (int i = 1; i <= n; ++i) {
        lua_pushvalue(L, 1);
        lua_pushliteral(L, "hello native");
        checked(L, lua_pcall(L, 1, LUA_MULTRET, 0));
        size_t size;
        const char *s = lua_tolstring(L, 3, &size);
        assert(s && size == 12 && !memcmp(s, "hello native", size));
        sum += size;
        lua_settop(L, 2);
      }
      break;
    case 4:
      for (int i = 1; i <= n; ++i) {
        lua_pushvalue(L, 1);
        lua_pushvalue(L, 2);
        checked(L, lua_pcall(L, 1, LUA_MULTRET, 0));
        sum += lua_rawequal(L, 2, 3);
        lua_settop(L, 2);
      }
      break;
    default: abort();
  }
  return sum;
}

#ifdef OFFICIAL
#define meter(x) ((void)0)
#else
extern void meter(int start);
#endif

void bench_c(const char *source, int kind, int n, int warm, const char *module) {
  lua_State *L = luaL_newstate();
  assert(L);
  luaL_openlibs(L);
  checked(L, luaL_loadstring(L, source));
  if (module) {
    checked(L, luaL_loadstring(L, "local p,k=...;return assert(package.loadlib(p,'luaopen_bench'))()[k]"));
    lua_pushstring(L, module);
    static const char *names[] = {"empty", "integer", "multi", "text", "table"};
    lua_pushstring(L, names[kind]);
    checked(L, lua_pcall(L, 2, 1, 0));
  }
  lua_newtable(L);  /* reuse one table, including across warmup */
  batch(L, kind, warm, module != NULL);
  int64_t before = used(L);
  meter(1);
  uint64_t start = bench_clock();
  int64_t sum = batch(L, kind, n, module != NULL);
  uint64_t elapsed = bench_clock() - start;
  meter(0);
  printf("%s %llu %lld %lld\n", module ? "official_cb" :
#ifdef OFFICIAL
         "official_host",
#else
         "rs_c_host",
#endif
         (unsigned long long)elapsed, (long long)sum, (long long)(used(L)-before));
  lua_close(L);
}

#ifdef OFFICIAL
int main(int argc, char **argv) {
  assert(argc == 8);
  int k = atoi(argv[1]), n = atoi(argv[2]), w = atoi(argv[3]);
  assert(k >= 0 && k < 5 && n > 0 && w > 0);
  if (atoi(argv[7])) bench_c(argv[5], k, n, w, NULL);
  bench_c(argv[4], k, n, w, argv[6]);
  if (!atoi(argv[7])) bench_c(argv[5], k, n, w, NULL);
  return 0;
}
#endif
#endif
