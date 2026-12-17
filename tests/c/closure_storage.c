/* A closure's upvalue list shares its allocation. Measure through
 * lua_Alloc with the stack and the call frame already reserved. */
#include "alloc.h"
#include "lauxlib.h"
#include <stdio.h>

static int noop(lua_State *L) { (void)L; return 0; }

static void cclosure(int n) {
  Ledger m = {0};
  lua_State *L = lua_newstate(tracked_alloc, &m, 35);
  assert(L && lua_checkstack(L, n+8));
  lua_gc(L, LUA_GCSTOP);
  for (int i = 0; i < n; ++i) lua_pushinteger(L, i+1);
  size_t bytes = m.bytes, blocks = m.live;
  lua_pushcclosure(L, noop, n);
  assert(lua_gettop(L) == 1);
  assert(m.bytes - bytes == (n ? 32u + 16u*n : 0u));
  assert(m.live - blocks == (n != 0));
  for (int i = 1; i <= n; ++i) {
    assert(lua_getupvalue(L, 1, i));
    assert(lua_tointeger(L, -1) == i);
    lua_pop(L, 1);
  }
  assert(!lua_getupvalue(L, 1, n+1));
  lua_close(L);
  assert(!m.live && !m.bytes);
}

static void luaclosure(int n) {
  Ledger m = {0};
  lua_State *L = lua_newstate(tracked_alloc, &m, 41);
  assert(L && lua_checkstack(L, 300));
  lua_gc(L, LUA_GCSTOP);
  char src[16384];
  size_t used = (size_t)sprintf(src, "if not ... then return false end\n");
  for (int i = 1; i <= n; ++i)
    used += (size_t)sprintf(src+used, "local v%d=%d\n", i, i);
  used += (size_t)sprintf(src+used, "return function() local s=0\n");
  for (int i = 1; i <= n; ++i)
    used += (size_t)sprintf(src+used, "s=s+v%d\n", i);
  used += (size_t)sprintf(src+used, "return s end");
  assert(used < sizeof src && !luaL_loadbuffer(L, src, used, "=cells"));
  lua_pushvalue(L, 1);
  lua_pushboolean(L, 0);
  lua_call(L, 1, 1);
  assert(!lua_toboolean(L, 2));
  lua_pop(L, 1);
  lua_pushvalue(L, 1);
  lua_pushboolean(L, 1);
  size_t bytes = m.bytes, blocks = m.live;
  lua_call(L, 1, 1);
  assert(lua_gettop(L) == 2 && lua_isfunction(L, 2));
  /* One 32-byte header, n eight-byte pointers, n forty-byte cells. */
  printf("captures %d %zu %zu\n", n, m.bytes-bytes, m.live-blocks);
  assert(m.bytes - bytes == 32u + 48u*n);
  assert(m.live - blocks == 1u + (unsigned)n);
  for (int i = 1; i <= n; ++i) {
    assert(lua_getupvalue(L, 2, i));
    assert(lua_tointeger(L, -1) == i);
    lua_pop(L, 1);
  }
  assert(!lua_getupvalue(L, 2, n+1));
  if (n > 1) {
    assert(lua_upvalueid(L, 2, 1) != lua_upvalueid(L, 2, n));
    lua_upvaluejoin(L, 2, 1, 2, n);
    assert(lua_upvalueid(L, 2, 1) == lua_upvalueid(L, 2, n));
    lua_gc(L, LUA_GCCOLLECT);
    lua_pushinteger(L, 77);
    assert(lua_setupvalue(L, 2, n));
  }
  lua_call(L, 0, 1);
  int expected = n*(n+1)/2 + (n > 1 ? 154 - n - 1 : 0);
  assert(lua_tointeger(L, -1) == expected);
  lua_close(L);
  assert(!m.live && !m.bytes);
}

int main(void) {
  const int sizes[] = {0, 1, 2, 3, 8, 16, 31, 64, 127, 180, 255};
  for (size_t i = 0; i < sizeof sizes / sizeof sizes[0]; ++i) {
    cclosure(sizes[i]);
    if (sizes[i] <= 180) luaclosure(sizes[i]);
  }
  puts("C and Lua closures, closed-cell sharing and moving allocation OK");
}
