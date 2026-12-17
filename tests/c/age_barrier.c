/* Reference-only internal age checks follow gengc.lua:135-159. The same
 * public operations and value checks run against both libraries. */
#include "lauxlib.h"
#include <assert.h>
#include <stdio.h>
#ifdef REFERENCE_AGES
#include "lstate.h"
#include "lgc.h"
#define AGE(obj, expected) assert(getage((const GCObject *)(obj)) == (expected))
#else
#define AGE(obj, expected) ((void)(obj))
#endif

int main(void) {
  lua_State *L = luaL_newstate();
  assert(L);
  lua_gc(L, LUA_GCGEN);
  lua_newuserdatauv(L, 0, 2);
#ifdef REFERENCE_AGES
  const void *owner = gcvalue(s2v(L->top.p - 1));
#else
  const void *owner = lua_topointer(L, 1);
#endif
  for (int i=0; i<128; ++i) {
    lua_gc(L, LUA_GCCOLLECT);
    lua_gc(L, LUA_GCSTOP);
    AGE(owner, G_OLD);
    lua_createtable(L, 1, 0);
    const void *child = lua_topointer(L, -1);
    lua_pushinteger(L, i+234);
    lua_rawseti(L, -2, 1);
    assert(lua_setiuservalue(L, 1, 1));
    AGE(owner, G_TOUCHED1);
    AGE(child, G_NEW);
    lua_gc(L, LUA_GCSTEP, (size_t)0);
    AGE(owner, G_TOUCHED2);
    AGE(child, G_SURVIVAL);
    /* A second write while already remembered must renew both scans. */
    lua_newtable(L);
    const void *second = lua_topointer(L, -1);
    assert(lua_setiuservalue(L, 1, 2));
    AGE(owner, G_TOUCHED1);
    AGE(second, G_NEW);
    lua_gc(L, LUA_GCSTEP, (size_t)0);
    AGE(owner, G_TOUCHED2);
    AGE(second, G_SURVIVAL);
    AGE(child, G_OLD1);
    lua_gc(L, LUA_GCSTEP, (size_t)0);
    AGE(owner, G_OLD);
    AGE(child, G_OLD);
    AGE(second, G_OLD1);
    assert(lua_getiuservalue(L, 1, 2) == LUA_TTABLE);
    assert(lua_topointer(L, -1) == second);
    lua_pop(L, 1);
    assert(lua_getiuservalue(L, 1, 1) == LUA_TTABLE);
    assert(lua_topointer(L, -1) == child);
    lua_rawgeti(L, -1, 1);
    assert(lua_tointeger(L, -1) == 234+i);
    lua_pop(L, 2);
    lua_gc(L, LUA_GCRESTART);
  }
  /* gengc.lua:46-50 uses a forward barrier for a new metatable. */
  lua_settop(L, 0);
  lua_newtable(L);
  lua_gc(L, LUA_GCCOLLECT);
  lua_gc(L, LUA_GCSTOP);
  for (int i = 0; i < 128; ++i) {
    lua_gc(L, LUA_GCCOLLECT);
    lua_newtable(L);
    const void *mt = lua_topointer(L, -1);
    assert(lua_setmetatable(L, 1));
    AGE(mt, G_OLD0);
    lua_gc(L, LUA_GCSTEP, (size_t)0);
    AGE(mt, G_OLD1);
    lua_gc(L, LUA_GCSTEP, (size_t)0);
    AGE(mt, G_OLD);
    lua_gc(L, LUA_GCSTEP, (size_t)0);
    assert(lua_getmetatable(L, 1) && lua_topointer(L, -1) == mt);
    lua_pop(L, 1);
  }
  lua_close(L);
  puts("128 userdata and 128 metatable barrier cycles OK");
}
