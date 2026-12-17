/* Reference-only internal probes, following Lua 5.5.1 api.lua:811-820. */
#include "lauxlib.h"
#include "lstate.h"
#include "lgc.h"
#include <assert.h>
#include <stdio.h>

int main(void) {
  lua_State *L = luaL_newstate();
  assert(L);
  lua_gc(L, LUA_GCINC);
  lua_newuserdatauv(L, 0, 1);
  GCObject *owner = gcvalue(s2v(L->top.p - 1));
  lua_newtable(L);
  lua_newtable(L);
  lua_pushliteral(L, "v");
  lua_setfield(L, -2, "__mode");
  lua_setmetatable(L, 2);
  lua_gc(L, LUA_GCCOLLECT);
  lua_gc(L, LUA_GCSTOP);
  for (int i = 0; i < 128; ++i) {
    luaC_runtilstate(L, GCSenteratomic, 0);
    assert(isblack(owner));
    lua_newtable(L);
    GCObject *child = gcvalue(s2v(L->top.p - 1));
    assert(iswhite(child));
    assert(lua_setiuservalue(L, 1, 1));
    assert(isgray(owner) && iswhite(child));
    luaC_runtilstate(L, GCSswpallgc, 0);
    luaC_runtilstate(L, GCSpause, 1);
    assert(lua_getiuservalue(L, 1, 1) == LUA_TTABLE);
    assert(gcvalue(s2v(L->top.p - 1)) == child);
    lua_rawseti(L, 2, 1);
    lua_pushnil(L);
    assert(lua_setiuservalue(L, 1, 1));
    lua_gc(L, LUA_GCCOLLECT);
    assert(lua_rawgeti(L, 2, 1) == LUA_TNIL);
    lua_pop(L, 1);
  }
  /* Slot 1 is weak-only. Slot 2 also has a stack root for one cycle. */
  for (int i = 0; i < 128; ++i) {
    luaC_runtilstate(L, GCSswpallgc, 0);
    assert(G(L)->gcstate == GCSswpallgc);
    lua_newtable(L);
    const void *weak = lua_topointer(L, -1);
    lua_rawseti(L, 2, 1);
    lua_newtable(L);
    lua_pushvalue(L, -1);
    lua_rawseti(L, 2, 2);
    assert(G(L)->gcstate == GCSswpallgc);
    luaC_runtilstate(L, GCSpause, 1);
    assert(lua_rawgeti(L, 2, 1) == LUA_TTABLE && lua_topointer(L, -1) == weak);
    lua_pop(L, 1);
    luaC_runtilstate(L, GCSenteratomic, 0);
    assert(lua_rawgeti(L, 2, 1) == LUA_TTABLE && lua_topointer(L, -1) == weak);
    lua_pop(L, 1);
    luaC_runtilstate(L, GCSswpallgc, 0);
    assert(lua_rawgeti(L, 2, 1) == LUA_TNIL);
    lua_pop(L, 1);
    assert(lua_rawgeti(L, 2, 2) == LUA_TTABLE && lua_rawequal(L, 3, -1));
    lua_pop(L, 2);
    luaC_runtilstate(L, GCSpause, 1);
    assert(lua_rawgeti(L, 2, 2) == LUA_TTABLE);
    lua_pop(L, 1);
    lua_gc(L, LUA_GCCOLLECT);
    assert(lua_rawgeti(L, 2, 2) == LUA_TNIL);
    lua_pop(L, 1);
  }
  puts("C: 128 sweep allocation and weak-value cycles passed");
  lua_close(L);
  puts("C: 128 userdata barrier, survival and release cycles passed");
}
