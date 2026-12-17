#include "alloc.h"
#include <stdio.h>

static int counter(lua_State *L) {
  int idx=lua_upvalueindex(1);
  assert(lua_type(L,idx)==LUA_TNUMBER && lua_isinteger(L,idx));
  assert(lua_checkstack(L,(int)lua_tointeger(L,1)));
  assert(!strcmp(lua_tostring(L,lua_upvalueindex(2)),"held by closure"));
  lua_pushinteger(L,lua_tointeger(L,idx)+1);
  lua_copy(L,-1,idx);
  lua_gc(L,LUA_GCCOLLECT);
  return 1;
}

int main(void) {
  Ledger ledger={0};
  lua_State *L=lua_newstate(tracked_alloc,&ledger,10);
  assert(L);
  lua_pushinteger(L,38);
  lua_pushliteral(L,"held by closure");
  lua_pushcclosure(L,counter,2);
  assert(lua_gettop(L)==1 && lua_tocfunction(L,1)==counter);
  void *identity=lua_upvalueid(L,1,1);
  assert(identity && !lua_upvalueid(L,1,3));
  lua_pushinteger(L,39);
  assert(!strcmp(lua_setupvalue(L,1,1),""));
  for(int i=0;i<3;++i) {
    lua_pushvalue(L,1);
    lua_pushinteger(L,1000 << (i*2));
    assert(lua_pcall(L,1,1,0)==LUA_OK);
    assert(lua_tointeger(L,-1)==40+i && lua_upvalueid(L,1,1)==identity);
    assert(lua_getupvalue(L,1,1) && lua_tointeger(L,-1)==40+i);
    lua_pop(L,2);
  }
  assert(!lua_getupvalue(L,1,3) && lua_gettop(L)==1);
  lua_pushinteger(L,1);
  lua_pushinteger(L,2);
  lua_pushinteger(L,3);
  lua_rotate(L,2,-1);
  assert(lua_tointeger(L,2)==2 && lua_tointeger(L,4)==1);
  lua_rotate(L,-3,1);
  assert(lua_tointeger(L,2)==1 && lua_tointeger(L,4)==3);
  lua_settop(L,1);
  lua_pushvalue(L,1);
  assert(lua_setupvalue(L,1,1)); /* unrooted self-cycle */
  lua_pop(L,1);
  lua_gc(L,LUA_GCCOLLECT);
  lua_close(L);
  assert(!ledger.live && !ledger.bytes);
  puts("M02-C closure identity, shared mutation, relocating stacks and cycles OK");
}
