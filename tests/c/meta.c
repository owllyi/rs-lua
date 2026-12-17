#include "alloc.h"
#include <stdio.h>

static void check_tag(lua_State *L, int obj, int expected) {
  int n = lua_gettop(L);
  assert(lua_getmetatable(L,obj)==1 && lua_gettop(L)==n+1);
  assert(lua_getfield(L,-1,"tag")==LUA_TNUMBER);
  assert(lua_tointeger(L,-1)==expected);
  lua_pop(L,2);
}
static void tagged(lua_State *L, int obj, int tag) {
  lua_newtable(L);
  lua_pushinteger(L,tag); lua_setfield(L,-2,"tag");
  assert(lua_setmetatable(L,obj)==1);
}
int main(void) {
  Ledger ledger={0};
  lua_State *L=lua_newstate(tracked_alloc,&ledger,135);
  assert(L);
  lua_newtable(L); lua_newtable(L);
  assert(!lua_getmetatable(L,-2) && lua_gettop(L)==2);
  tagged(L,1,41); tagged(L,2,42);
  lua_gc(L,LUA_GCCOLLECT);
  check_tag(L,1,41);check_tag(L,-1,42);
  lua_pushinteger(L,123); tagged(L,3,43);
  lua_pop(L,1);
  lua_gc(L,LUA_GCCOLLECT);
  lua_pushnumber(L,0.5);check_tag(L,-1,43);
  lua_pushnil(L); assert(lua_setmetatable(L,-2));
  lua_pushinteger(L,55);assert(!lua_getmetatable(L,-1));lua_pop(L,2);
  for(int i=0;i<80;i++){
    lua_gc(L,LUA_GCSTEP,(size_t)1);
    tagged(L,1,100+i);
    lua_gc(L,LUA_GCSTEP,(size_t)1);
    check_tag(L,1,100+i);
  }
  lua_pushvalue(L,2);assert(lua_setmetatable(L,1));
  lua_pushvalue(L,1);assert(lua_setmetatable(L,2));
  lua_gc(L,LUA_GCCOLLECT);
  assert(lua_getmetatable(L,1) && lua_rawequal(L,2,-1));
  lua_settop(L,0);lua_gc(L,LUA_GCCOLLECT);
  lua_close(L);assert(!ledger.live && !ledger.bytes);
  puts("TM01 per-table and shared type metatables, GC roots, cycles and removal OK");
}
