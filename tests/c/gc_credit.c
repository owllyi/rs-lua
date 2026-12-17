/* Check the exact GC step boundary through the public API. A visible
 * external owner tells us whether the unreachable string was reclaimed. */
#include "alloc.h"
#include <stdio.h>

static const char marker[] =
    "discarded external result lets the host observe the next collection";
static void *release(void *ud, void *p, size_t old, size_t n) {
  assert(p == marker && old == sizeof marker && !n);
  ++*(int *)ud;
  return NULL;
}

static int noop(lua_State *L) { (void)L; return 0; }

static void check(int kind, int paused) {
  Ledger m = {0};
  int freed = 0;
  lua_State *L = lua_newstate(tracked_alloc, &m, 150);
  assert(L && !lua_gc(L, LUA_GCSTOP));
  assert(lua_gc(L, LUA_GCPARAM, LUA_GCPMINORMUL, 100) > 0);
  size_t initial = m.bytes;
  switch (kind) {
    case 0: break;
    case 1: lua_createtable(L, 11, 7); break;
    case 2: lua_newuserdatauv(L, 301, 0); break;
    case 3: lua_newuserdatauv(L, 301, 4); break;
    case 4: lua_newthread(L); break;
    case 5:
      for (int i = 0; i < 7; ++i) lua_pushinteger(L, i);
      lua_pushcclosure(L, noop, 7);
      break;
    case 6: lua_pushlstring(L, marker, sizeof marker-1); break;
    case 7: lua_pushexternalstring(L, marker, sizeof marker-1, NULL, NULL); break;
    case 8: lua_pushliteral(L, "small credit key"); break;
    default: assert(0);
  }
  /* On the default LP64 build the main thread with its stack costs
   * 216+720, the registry and the global table cost 79+48. */
  size_t marked = 1063 + m.bytes - initial;
  assert(lua_gc(L, LUA_GCGEN) == LUA_GCINC);
  if (paused) assert(lua_checkstack(L, 512));
  size_t before = m.bytes;
  lua_pushexternalstring(L, marker, sizeof marker-1, release, &freed);
  lua_pop(L, 1);
  size_t step = paused ? 20000 : marked - (m.bytes-before);
  assert(!lua_gc(L, LUA_GCISRUNNING));
  assert(step > 1 && !freed);
  lua_gc(L, LUA_GCSTEP, step-1);
  assert(!freed && !lua_gc(L, LUA_GCISRUNNING));
  lua_gc(L, LUA_GCSTEP, (size_t)1);
  assert(freed == 1 && !lua_gc(L, LUA_GCISRUNNING));
  lua_close(L);
  assert(freed == 1 && !m.live && !m.bytes);
  printf("kind=%d paused=%d marked=%zu step=%zu\n",kind,paused,marked,step);
}

int main(void) {
  for (int kind = 0; kind <= 8; ++kind) {
    check(kind, 0);
    check(kind, 1);
  }
  puts("marked sizes and paused GC checks OK");
  return 0;
}
