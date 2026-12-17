/* Build against matching private probes on both sides. A survival-age
 * userdata can gain a new metatable just before the next minor cycle. */
#include "lauxlib.h"
#include "lualib.h"
#include <assert.h>
#include <stdbool.h>
#include <stdio.h>
#ifdef REFERENCE_AGES
#include "lstate.h"
#include "lgc.h"
#else
extern int rs_test_gcage(const lua_State *);
extern bool rs_test_checkmemory(const lua_State *);
#endif

static int get_age(lua_State *L) {
  assert(lua_gettop(L) == 1);
#ifdef REFERENCE_AGES
  int age = getage(gcvalue(s2v(L->top.p - 1)));
#else
  int age = rs_test_gcage(L);
#endif
  assert(age >= 0);
  lua_pushinteger(L, age);
  return 1;
}

static int age(lua_State *L, int idx) {
  lua_pushcfunction(L, get_age);
  lua_pushvalue(L, idx);
  lua_call(L, 1, 1);
  int value = (int)lua_tointeger(L, -1);
  lua_pop(L, 1);
  return value;
}

int main(void) {
  lua_State *L = luaL_newstate();
  assert(L);
  luaL_openlibs(L);
  lua_gc(L, LUA_GCGEN);
  lua_gc(L, LUA_GCSTOP);
  for (int slots = 0; slots <= 1; ++slots) {
    for (int before = 0; before <= 2; ++before) {
      lua_settop(L, 0);
      lua_gc(L, LUA_GCCOLLECT);
      lua_newuserdatauv(L, 0, slots);
      for (int i = 0; i < before; ++i)
        lua_gc(L, LUA_GCSTEP, (size_t)0);
      lua_newtable(L);
      lua_pushvalue(L, 1);
      lua_setfield(L, 2, "owner");
      lua_createtable(L, 1, 0);
      lua_pushinteger(L, 42);
      lua_rawseti(L, 3, 1);
      lua_setfield(L, 2, "v");
      assert(lua_setmetatable(L, 1));
      for (int i = 0; i < 5; ++i) {
        /* Do not pin the metatable or its child across a collection. */
        assert(lua_gettop(L) == 1);
        if (i) lua_gc(L, LUA_GCSTEP, (size_t)0);
#ifndef REFERENCE_AGES
        assert(rs_test_checkmemory(L));
#endif
        assert(lua_getmetatable(L, 1));
        lua_getfield(L, 2, "owner");
        assert(lua_rawequal(L, 1, -1));
        lua_pop(L, 1);
        assert(lua_getfield(L, 2, "v") == LUA_TTABLE);
        lua_rawgeti(L, 3, 1);
        assert(lua_tointeger(L, 4) == 42);
        lua_pop(L, 1);
        int object = age(L, 1), mt = age(L, 2), child = age(L, 3);
        printf("%d %d %d %d %d %d\n", slots, before, i, object, mt, child);
        lua_settop(L, 1);
      }
    }
  }
  lua_close(L);
}
