#include "alloc.h"
#include <stdio.h>

static int freed;
static void *release(void *ud, void *ptr, size_t size, size_t n) {
  assert(ud==&freed && size==4 && n==0 && ptr);
  free(ptr); ++freed;
  return NULL;
}
static int warm(lua_State *L) { (void)L;return 0; }
static int entered;
static int fill(lua_State *L) {
  ++entered;
  lua_pushinteger(L,11);
  lua_rawseti(L,1,500);
  return 0;
}
/* A few dozen sparse numeric keys must fit without huge array requests. */
static void *bounded(void *ud, void *ptr, size_t old, size_t size) {
  if (size > 1024 * 1024) return NULL;
  return tracked_alloc(ud,ptr,old,size);
}
static int powers(lua_State *L) {
  lua_newtable(L);
  for (int i=0; i<=50; ++i) {
    lua_Integer key = (lua_Integer)1 << i;
    lua_pushnumber(L,(lua_Number)key);
    lua_pushinteger(L,i);
    lua_rawset(L,1);
  }
  for (int i=0; i<=50; ++i) {
    assert(lua_rawgeti(L,1,(lua_Integer)1 << i)==LUA_TNUMBER);
    assert(lua_tointeger(L,-1)==i);
    lua_pop(L,1);
  }
  return 0;
}
int main(void) {
  Ledger ledger={0};
  lua_State *L=lua_newstate(bounded,&ledger,234);
  assert(L);
  lua_pushcfunction(L,powers);
  assert(lua_pcall(L,0,0,0)==LUA_OK);
  lua_pushglobaltable(L);
  assert(lua_istable(L,-1));
  lua_pop(L,1);
  assert(lua_rawgeti(L,LUA_REGISTRYINDEX,LUA_RIDX_MAINTHREAD)==LUA_TTHREAD);
  assert(lua_tothread(L,-1)==L);
  lua_pop(L,1);

  lua_newtable(L);
  for (int i=1;i<=4096;++i) {
    lua_pushinteger(L,3*i);
    lua_rawseti(L,1,i);
  }
  assert(lua_rawlen(L,1)==4096);
  for(int i=1;i<150;++i) {
    char key[40];
    snprintf(key,sizeof(key),"key-%d",i);
    lua_pushinteger(L,5*i);
    lua_setfield(L,1,key);
    lua_pushinteger(L,9*i);
    lua_rawseti(L,1,-i);
  }
  lua_pushinteger(L,8);
  lua_rawseti(L,1,INT64_MAX);
  lua_gc(L,LUA_GCCOLLECT);
  for(int i=1;i<=4096;++i) {
    assert(lua_rawgeti(L,1,i)==LUA_TNUMBER && lua_tointeger(L,-1)==3*i);
    lua_pop(L,1);
  }
  for(int i=1;i<150;++i) {
    char key[40];
    snprintf(key,sizeof(key),"key-%d",i);
    assert(lua_getfield(L,1,key)==LUA_TNUMBER && lua_tointeger(L,-1)==5*i);
    lua_pop(L,1);
    assert(lua_rawgeti(L,1,-i)==LUA_TNUMBER && lua_tointeger(L,-1)==9*i);
    lua_pop(L,1);
    lua_pushnil(L); lua_setfield(L,1,key);
    assert(lua_getfield(L,1,key)==LUA_TNIL);lua_pop(L,1);
  }
  assert(lua_rawgeti(L,1,INT64_MAX)==LUA_TNUMBER && lua_tointeger(L,-1)==8);
  lua_pop(L,1);
  lua_pushnil(L);lua_rawseti(L,1,4096);
  assert(lua_rawlen(L,1)==4095);
  /* An externally owned short key has long-string storage. */
  lua_pushexternalstring(L,"abc",3,NULL,NULL);lua_pushinteger(L,11);lua_rawset(L,1);
  assert(lua_getfield(L,1,"abc")==LUA_TNUMBER && lua_tointeger(L,-1)==11);lua_pop(L,1);
  lua_pushinteger(L,12);lua_setfield(L,1,"abc");
  lua_pushexternalstring(L,"abc",3,NULL,NULL);
  assert(lua_rawget(L,1)==LUA_TNUMBER && lua_tointeger(L,-1)==12);lua_pop(L,1);
  lua_pushnil(L);lua_setfield(L,1,"abc");
  lua_pushexternalstring(L,"abc",3,NULL,NULL);assert(lua_rawget(L,1)==LUA_TNIL);lua_pop(L,1);
  lua_pushliteral(L,"test");lua_pushinteger(L,99);lua_rawset(L,-3);
  lua_pushliteral(L,"test");assert(lua_rawget(L,1)==LUA_TNUMBER && lua_tointeger(L,-1)==99);
  lua_pop(L,1);

  lua_newtable(L);
  lua_pushvalue(L,1);lua_setfield(L,2,"parent");
  lua_pushvalue(L,2);lua_setfield(L,1,"child");
  char *data=malloc(4);memcpy(data,"abc",4);
  lua_pushexternalstring(L,data,3,release,&freed);
  lua_setfield(L,2,"buffer");
  lua_settop(L,1);
  lua_gc(L,LUA_GCCOLLECT);
  assert(!freed);
  lua_pushvalue(L,1);lua_setfield(L,LUA_REGISTRYINDEX,"myroot");
  lua_settop(L,0);lua_gc(L,LUA_GCCOLLECT);assert(!freed);
  lua_pushnil(L);lua_setfield(L,LUA_REGISTRYINDEX,"myroot");
  lua_gc(L,LUA_GCCOLLECT);assert(freed==1);

  lua_newtable(L);
  lua_pushinteger(L,123);lua_rawseti(L,1,1);
  lua_pushcfunction(L,warm);
  assert(lua_pcall(L,0,0,0)==LUA_OK);
  lua_pushcfunction(L,fill);
  lua_pushvalue(L,1);
  ledger.fail_at=ledger.allocations+1;
  assert(lua_pcall(L,1,0,0)==LUA_ERRMEM);
  ledger.fail_at=0;
  assert(entered==1);
  lua_pop(L,1);
  assert(lua_rawgeti(L,1,1)==LUA_TNUMBER && lua_tointeger(L,-1)==123);
  lua_pop(L,1);
  assert(lua_rawgeti(L,1,500)==LUA_TNIL);
  lua_pop(L,1);
  lua_pushinteger(L,42);lua_rawseti(L,1,500);
  assert(lua_rawgeti(L,1,500)==LUA_TNUMBER && lua_tointeger(L,-1)==42);
  lua_close(L);
  assert(!ledger.live && !ledger.bytes && freed==1);
  puts("T01/M03 dense and sparse keys, rehash, registry roots, cycles, OOM OK");
}
