/* Follow-up for the general userdata finalizer implementation.
 * The only reference to the suspended coroutine disappears here. */
#include "alloc.h"
#include "lauxlib.h"
#include <stdio.h>

static void *watched;
static int frees;
static void *watch_alloc(void *ud, void *p, size_t old, size_t n) {
  if (p && p == watched && !n) {
    ++frees;
    watched = NULL;
  }
  return tracked_alloc(ud, p, old, n);
}

static int hold(lua_State *T) {
  luaL_Buffer b;
  watched = luaL_buffinitsize(T, &b, 3072);
  assert(watched && b.b == watched && lua_type(T, -1) == LUA_TUSERDATA);
  return lua_yield(T, 0);
}

int main(void) {
  Ledger heap = {0};
  lua_State *L = lua_newstate(watch_alloc, &heap, 73);
  assert(L);
  lua_State *T = lua_newthread(L);
  lua_pushcfunction(T, hold);
  int n;
  assert(lua_resume(T, L, 0, &n) == LUA_YIELD && n == 0);
  lua_gc(L, LUA_GCCOLLECT);
  assert(watched && !frees);
  lua_pop(L, 1);
  lua_gc(L, LUA_GCCOLLECT);
  lua_gc(L, LUA_GCCOLLECT);
  int before_close = frees;
  lua_close(L);
  printf("unreachable coroutine buffer: released before close=%d total releases=%d live=%zu bytes=%zu\n",
         before_close, frees, heap.live, heap.bytes);
  return before_close != 1 || frees != 1 || heap.live || heap.bytes;
}
