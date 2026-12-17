#include "alloc.h"
#include "lauxlib.h"
#include <stdio.h>

static void load(lua_State *L,const char *path) {
  FILE *f=fopen(path,"rb");assert(f);
  fseek(f,0,SEEK_END);long size=ftell(f);rewind(f);
  char *buf=malloc(size);
  assert(buf && size>0 && fread(buf,1,(size_t)size,f)==(size_t)size);
  assert(luaL_loadbufferx(L,buf,(size_t)size,path,"b")==LUA_OK);
  fclose(f);free(buf);
  assert(lua_pcall(L,0,LUA_MULTRET,0)==LUA_OK);
}
static int fail(lua_State *L) {
  lua_pushinteger(L,-123);return lua_error(L);
}
static void chain(lua_State *L,int depth) {
  for (int i=0;i<depth;i++) {
    lua_pushvalue(L,1);
    lua_insert(L,2);
    assert(lua_pcall(L,1,1,0)==LUA_OK);
  }
}
static int run(lua_State *L) {
  lua_pushvalue(L,2);
  lua_pushinteger(L,7);
  return lua_pcall(L,1,1,0);
}
static int relay_result(lua_State *L) {
  assert(lua_gettop(L)==3 && lua_isnil(L,1));
  assert(lua_tointeger(L,2)==37 && lua_tointeger(L,3)==5);
  return 2;
}
static void relay(lua_State *L,int depth) {
  lua_pushvalue(L,1);
  lua_pushcfunction(L,relay_result);
  lua_pushinteger(L,depth);
  lua_pushnil(L);lua_pushinteger(L,37);lua_pushinteger(L,5);
  assert(lua_pcall(L,5,LUA_MULTRET,0)==LUA_OK);
  assert(lua_gettop(L)==3 && lua_tointeger(L,2)==37 && lua_tointeger(L,3)==5);
  lua_pop(L,2);
}
int main(int argc,char **argv) {
  assert(argc==4);
  lua_State *L=luaL_newstate();assert(L);
  load(L,argv[1]);
  assert(lua_gettop(L)==2);
  chain(L,4096);
  assert(run(L)==LUA_OK && lua_tointeger(L,-1)==4103);
  lua_settop(L,1);
  lua_pushcfunction(L,fail);
  chain(L,1024);
  assert(run(L)==LUA_ERRRUN && lua_tointeger(L,-1)==-123);
  lua_settop(L,0);
  lua_gc(L,LUA_GCCOLLECT);
  load(L,argv[2]);
  int expected[]={2,1,0,4,3,5,0,7,6};
  assert(lua_gettop(L)==9);
  for (int i=1;i<=9;++i) {
    if (!expected[i-1]) assert(lua_isnil(L,i));
    else assert(lua_isinteger(L,i) && lua_tointeger(L,i)==expected[i-1]);
  }
  lua_close(L);
  Ledger ledger={0};
  L=lua_newstate(tracked_alloc,&ledger,123);assert(L);
  load(L,argv[1]);
  chain(L,48);
  ledger.fail_at=ledger.allocations+1;
  assert(run(L)==LUA_ERRMEM);
  ledger.fail_at=0;
  lua_pop(L,1);
  assert(run(L)==LUA_OK && lua_tointeger(L,-1)==55);
  lua_settop(L,0);
  load(L,argv[3]);
  assert(lua_checkstack(L,120));
  relay(L,20);
  size_t prev=ledger.allocations;
  relay(L,100000);
  assert(ledger.allocations==prev);
  lua_pushcfunction(L,fail);lua_pushinteger(L,1000);
  assert(lua_pcall(L,2,0,0)==LUA_ERRRUN && lua_tointeger(L,-1)==-123);
  lua_close(L);
  assert(!ledger.live && !ledger.bytes);
  puts("F02 4096 Lua calls, C error unwind, open results, OOM retry, 100000 tail calls OK");
}
