/* Exercise registration, resurrection and re-registration both before and
 * after promotion. A Lua finalizer may rearm the object while its batch is
 * being drained, with other objects still waiting for their first call. */
#include "lauxlib.h"
#include "lualib.h"
#include <assert.h>
#include <stdbool.h>
#include <stdio.h>
#include <string.h>
#ifdef CHECK_HEAP
extern bool rs_test_checkmemory(const lua_State *);
#define VERIFY(L) assert(rs_test_checkmemory(L))
#else
#define VERIFY(L) ((void)0)
#endif

enum { N = 12 };
static int calls[N], order[2*N], count;

static void check_object(lua_State *L, int slot, int id) {
  assert(lua_getmetatable(L, slot));
  assert(lua_getfield(L, -1, "id") == LUA_TNUMBER);
  assert(lua_tointeger(L, -1) == id);
  lua_pop(L, 1);
  assert(lua_getfield(L, -1, "child") == LUA_TTABLE);
  assert(lua_rawgeti(L, -1, 1) == LUA_TNUMBER);
  assert(lua_tointeger(L, -1) == 1000 + id);
  lua_pop(L, 1);
  if (id%3 == 0) {
    assert(lua_rawgeti(L, slot, 1) == LUA_TTABLE);
    assert(lua_rawequal(L, -1, -2));
    lua_pop(L, 1);
  } else {
    assert(lua_rawlen(L, slot) == 19);
    assert(((unsigned char *)lua_touserdata(L, slot))[18] == id);
    if (id%3 == 2) {
      assert(lua_getiuservalue(L, slot, 1) == LUA_TTABLE);
      assert(lua_rawequal(L, -1, -2));
      lua_pop(L, 1);
    }
  }
  lua_pop(L, 2);
}

static int finalize(lua_State *L) {
  int id = (int)lua_tointeger(L, lua_upvalueindex(1));
  assert(id >= 0 && id < N && calls[id] < 2 && count < 2*N);
  order[count++] = id;
  check_object(L, 1, id);
  VERIFY(L);
  if (++calls[id] == 1) {
    assert(lua_getmetatable(L, 1));
    assert(lua_setmetatable(L, 1));
    lua_getfield(L, LUA_REGISTRYINDEX, "rescued");
    lua_pushvalue(L, 1);
    lua_rawseti(L, -2, id+1);
    lua_pop(L, 1);
    VERIFY(L);
  }
  return 0;
}

static int permute(int i) { return (5*i + 7)%N; }

static void scenario(int gen, int before, int switch_mode, int close_only) {
  lua_State *L = luaL_newstate();
  assert(L && lua_checkstack(L, 64));
  memset(calls, 0, sizeof calls);
  count = 0;
  lua_createtable(L, N, 0);
  lua_setfield(L, LUA_REGISTRYINDEX, "rescued");
  lua_gc(L, gen ? LUA_GCGEN : LUA_GCINC);
  lua_gc(L, LUA_GCSTOP);
  lua_gc(L, LUA_GCCOLLECT);
  for (int id = 0; id < N; ++id) {
    if (id%3 == 0) lua_createtable(L, 1, 0);
    else memset(lua_newuserdatauv(L, 19, id%3-1), id, 19);
  }
  for (int i = 0; i < before; ++i) lua_gc(L, LUA_GCSTEP, (size_t)0);
  for (int i = 0; i < N; ++i) {
    int id = permute(i), slot = id+1;
    lua_createtable(L, 0, 3);
    lua_pushinteger(L, id);
    lua_setfield(L, -2, "id");
    lua_pushinteger(L, id);
    lua_pushcclosure(L, finalize, 1);
    lua_setfield(L, -2, "__gc");
    lua_createtable(L, 1, 0);
    lua_pushinteger(L, 1000+id);
    lua_rawseti(L, -2, 1);
    if (id%3 == 0) {
      lua_pushvalue(L, -1);
      lua_rawseti(L, slot, 1);
    } else if (id%3 == 2) {
      lua_pushvalue(L, -1);
      assert(lua_setiuservalue(L, slot, 1));
    }
    lua_setfield(L, -2, "child");
    assert(lua_setmetatable(L, slot));
    assert(lua_getmetatable(L, slot));
    assert(lua_setmetatable(L, slot));
    VERIFY(L);
  }
  if (switch_mode) lua_gc(L, gen ? LUA_GCINC : LUA_GCGEN);
  assert(!count);
  lua_settop(L, 0);
  lua_gc(L, LUA_GCSTEP, (size_t)0);
  VERIFY(L);
  lua_gc(L, LUA_GCCOLLECT);
  assert(count == N);
  for (int i = 0; i < N; ++i) assert(order[i] == permute(N-1-i));
  for (int j = 0; j < 4; ++j) {
    lua_gc(L, LUA_GCSTEP, (size_t)0);
    VERIFY(L);
  }
  lua_getfield(L, LUA_REGISTRYINDEX, "rescued");
  for (int id = 0; id < N; ++id) {
    lua_rawgeti(L, 1, id+1);
    check_object(L, 2, id);
    lua_pop(L, 1);
  }
  lua_settop(L, 0);
  if (!close_only) {
    lua_pushnil(L);
    lua_setfield(L, LUA_REGISTRYINDEX, "rescued");
    lua_gc(L, LUA_GCCOLLECT);
    lua_gc(L, LUA_GCCOLLECT);
    VERIFY(L);
    assert(count == 2*N);
  }
  lua_close(L);
  assert(count == 2*N);
  for (int i = 0; i < N; ++i) {
    assert(calls[i] == 2);
    assert(order[N+i] == permute(i));
  }
}

int main(void) {
  for (int gen = 0; gen < 2; ++gen)
    for (int before = 0; before < 4; ++before)
      for (int change = 0; change < 2; ++change)
        for (int close = 0; close < 2; ++close)
          scenario(gen, before, change, close);
  puts("finalizers: 32 registration and resurrection scenarios, 768 ordered calls OK");
}
