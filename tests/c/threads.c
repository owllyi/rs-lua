#include "alloc.h"
#include "lauxlib.h"
#include <stdio.h>
static int panicfn(lua_State *L) { (void)L; abort(); }
static void hook(lua_State *L, lua_Debug *ar) { (void)L; (void)ar; }
static int create(lua_State *L) { lua_newthread(L); return 1; }

static void exercise(lua_State *L) {
  memset(lua_getextraspace(L), 0x34, LUA_EXTRASPACE);
  assert(lua_pushthread(L)); lua_pop(L,1);
  lua_sethook(L,hook,LUA_MASKCOUNT,17);
  lua_State *T=lua_newthread(L);
  assert(lua_gethook(T)==hook && lua_gethookmask(T)==LUA_MASKCOUNT && lua_gethookcount(T)==17);
  lua_sethook(L,NULL,0,0);
  assert(!memcmp(lua_getextraspace(T),lua_getextraspace(L),LUA_EXTRASPACE));
  memset(lua_getextraspace(T),0x5e,LUA_EXTRASPACE);
  lua_State *U=lua_newthread(T);
  assert(!memcmp(lua_getextraspace(U),lua_getextraspace(L),LUA_EXTRASPACE));
  assert(lua_atpanic(T,panicfn)==NULL && lua_atpanic(U,NULL)==panicfn);
  assert(lua_status(T)==LUA_OK && lua_status(U)==LUA_OK);
  assert(lua_gettop(L)==1 && lua_gettop(T)==1 && lua_gettop(U)==0);
  assert(lua_tothread(L,-1)==T && lua_tothread(T,-1)==U);
  assert(!lua_pushthread(U)); lua_xmove(U,T,1);
  assert(lua_rawequal(T,-1,-2)); lua_pop(T,1);
  assert(lua_rawgeti(U,LUA_REGISTRYINDEX,LUA_RIDX_MAINTHREAD)==LUA_TTHREAD);
  assert(lua_tothread(U,-1)==L);lua_pop(U,1);
  lua_newtable(U);
  lua_pushinteger(U,412);lua_setfield(U,-2,"v");
  lua_pushvalue(U,-1);lua_setglobal(U,"shared");
  assert(lua_getglobal(L,"shared")==LUA_TTABLE);
  lua_xmove(L,U,1);assert(lua_rawequal(U,1,2));
  lua_settop(U,0);
  assert(lua_checkstack(T,4000));
  assert(lua_checkstack(U,4000));
  for (int i=0;i<3000;i++) lua_pushinteger(T,i);
  lua_xmove(T,U,3000);lua_xmove(U,U,1);
  lua_gc(U,LUA_GCCOLLECT);
  lua_gc(L,LUA_GCCOLLECT);
  for (int i=0;i<3000;i++) assert(lua_tointeger(U,i+1)==i);
  lua_settop(U,0);
  for(int i=0;i<30;i++) {
    lua_gc(L,LUA_GCSTEP,1);
    lua_newtable(T);
    lua_pushinteger(T,i);lua_rawseti(T,-2,1);
    lua_xmove(T,U,1);
    lua_gc(T,LUA_GCSTEP,1);
  }
  lua_gc(L,LUA_GCCOLLECT);
  for(int i=0;i<30;i++) {
    lua_rawgeti(U,i+1,1);
    assert(lua_tointeger(U,-1)==i); lua_pop(U,1);
  }
  assert(luaL_loadstring(U,"return function(n) shared.v=shared.v+n; return shared.v end")==LUA_OK);
  assert(lua_pcall(U,0,1,0)==LUA_OK);
  lua_xmove(U,L,1);
  lua_pushinteger(L,9);assert(lua_pcall(L,1,1,0)==LUA_OK);
  assert(lua_tointeger(L,-1)==421);lua_pop(L,1);
  assert(!lua_pushthread(T));lua_xmove(T,U,1);
  lua_settop(L,0);lua_gc(L,LUA_GCCOLLECT);
}

int main(void) {
  Ledger a={0};lua_State *L=lua_newstate(tracked_alloc,&a,123);assert(L);
  exercise(L);
  for(int i=1;i<=3;i++) {
    lua_pushcfunction(L,create);a.fail_at=a.allocations+i;
    int status=lua_pcall(L,0,1,0);a.fail_at=0;
    if(i<=2)assert(status==LUA_ERRMEM);
    else assert(status==LUA_ERRMEM || (status==LUA_OK && lua_isthread(L,-1)));
    lua_pop(L,1);lua_gc(L,LUA_GCCOLLECT);
  }
  lua_State *T=lua_newthread(L);
  lua_close(T);
  assert(!a.live && !a.bytes);
  puts("threads: independent stacks, shared globals, GC cycles, extraspace and OOM OK");
}
