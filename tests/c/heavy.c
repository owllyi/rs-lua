/* The unmodified Lua 5.5.1 heavy.lua enables only toomanyidx(). Fail
 * allocations over a fixed live-byte budget and check same-state recovery. */
#include "lua.h"
#include "lauxlib.h"
#include "lualib.h"
#include <assert.h>
#include <stdio.h>
#include <stdlib.h>

typedef struct {
  size_t live, bytes, peak, limit, refusals, requested;
} Budget;

static void *budget_alloc(void *ud, void *ptr, size_t old, size_t n) {
  Budget *b = ud;
  if (!ptr) old = 0;  /* A type tag, not a byte count, on a new allocation. */
  assert(old <= b->bytes && b->bytes <= b->limit);
  if (!n) {
    if (ptr) {
      assert(b->live);
      --b->live;
      b->bytes -= old;
      free(ptr);
    }
    return NULL;
  }
  if (n > b->limit - (b->bytes - old)) {
    ++b->refusals;
    b->requested = n;
    return NULL;
  }
  int fresh = ptr == NULL;
  void *p = realloc(ptr, n);
  assert(p);
  b->live += fresh;
  b->bytes = b->bytes - old + n;
  if (b->bytes > b->peak) b->peak = b->bytes;
  return p;
}

int main(int argc, char **argv) {
  if (argc != 2) return 2;
  Budget b = {0};
  b.limit = strtoul(argv[1], NULL, 10);
  if (b.limit < (256u << 10) || b.limit > (4u << 20)) return 2;
  lua_State *L = lua_newstate(budget_alloc, &b, 321u);
  assert(L);
  luaL_openlibs(L);
  assert(!b.refusals);
  int status = luaL_loadfilex(L, "heavy.lua", "t");
  assert(status == LUA_OK && !b.refusals);
  status = lua_pcall(L, 0, LUA_MULTRET, 0);
  if (status != LUA_OK) {
    fprintf(stderr, "heavy status=%d error=%s\n", status, lua_tostring(L, -1));
    return 1;
  }
  assert(lua_gettop(L) == 0 && b.refusals && b.requested);
  size_t denied = b.refusals;
  lua_gc(L, LUA_GCCOLLECT);
  assert(luaL_loadstring(L, "local a = {19, 23}; return a[1] + a[2]") == LUA_OK);
  assert(lua_pcall(L, 0, 1, 0) == LUA_OK);
  assert(lua_isinteger(L, -1) && lua_tointeger(L, -1) == 42);
  lua_close(L);
  assert(!b.bytes && !b.live && b.refusals == denied);
  printf("limit=%zu peak=%zu refusals=%zu requested=%zu recovered=42 live=0 bytes=0\n",
         b.limit, b.peak, b.refusals, b.requested);
  return 0;
}
