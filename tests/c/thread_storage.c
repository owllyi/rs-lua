/* C Lua 5.5.1 on LP64. The allocator moves every resized allocation.
 * Check net bytes, not whether a frame was added by realloc or malloc. */
#include "alloc.h"
#include "lauxlib.h"
#include <stdio.h>

/* The full build also stores Rust continuation state in each coroutine. */
#ifdef RS_LUA_FULL
enum { THREAD_BYTES = 240 };
#else
enum { THREAD_BYTES = 216 };
#endif

static int pause_at(lua_State *L) {
  assert(lua_gettop(L) == 1 && lua_tointeger(L, 1) == 42);
  return lua_yield(L, 1);
}

static void measure(int depth) {
  Ledger m = {0};
  lua_State *L = lua_newstate(tracked_alloc, &m, 33);
  assert(L);
  lua_gc(L, LUA_GCSTOP);
  if (depth == 2) {
    assert(luaL_loadstring(L, "local y = ...; local v = y(42); return v+1") == LUA_OK);
  }
  memset(lua_getextraspace(L), 0xa5, LUA_EXTRASPACE);
  size_t bytes = m.bytes, blocks = m.live;
  lua_State *co = lua_newthread(L);
  assert(co && co != L && lua_tothread(L, -1) == co);
  assert(!memcmp(lua_getextraspace(co), lua_getextraspace(L), LUA_EXTRASPACE));
  assert(m.live == blocks+2 && m.bytes == bytes+THREAD_BYTES+720);
  assert(m.blocks[blocks].n == THREAD_BYTES && m.blocks[blocks+1].n == 720);
  if (depth == 2) {
    lua_pushvalue(L, 1);
    lua_xmove(L, co, 1);
  }
  lua_pushcfunction(co, pause_at);
  if (depth == 1) lua_pushinteger(co, 42);
  int n = -1;
  bytes = m.bytes;
  assert(lua_resume(co, L, 1, &n) == LUA_YIELD);
  assert(n == 1 && lua_tointeger(co, -1) == 42);
  printf("frames=%d bytes=%zu\n", depth, m.bytes-bytes);
  assert(m.bytes == bytes + 64u*depth);
  for (int i = 0; i <= depth; ++i) {
    lua_Debug ar;
    assert(lua_getstack(co, i, &ar) == (i < depth));
  }
  lua_pop(co, 1);
  lua_gc(L, LUA_GCCOLLECT);
  lua_pushinteger(co, 77);
  assert(lua_resume(co, L, 1, &n) == LUA_OK);
  assert(n == 1 && lua_tointeger(co, -1) == 76+depth);
  assert(lua_closethread(co, L) == LUA_OK);
  lua_close(L);
  assert(!m.bytes && !m.live);
}

int main(void) {
  measure(1);
  measure(2);
  puts("LP64 coroutine storage and suspension OK");
  return 0;
}
