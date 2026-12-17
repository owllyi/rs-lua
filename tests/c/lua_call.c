#include "alloc.h"
#include "lauxlib.h"
#include <stdio.h>
static int grow(lua_State *L) {
  assert(lua_gettop(L)==0);
  assert(lua_checkstack(L,50000));
  lua_gc(L,LUA_GCCOLLECT);
  return 0;
}
static int fail(lua_State *L) {
  lua_pushinteger(L,123);return lua_error(L);
}
static void load(lua_State *L,const char *path) {
  FILE *f=fopen(path,"rb");assert(f);
  fseek(f,0,SEEK_END);long size=ftell(f);rewind(f);
  char *buf=malloc(size);
  assert(buf && size>0 && fread(buf,1,(size_t)size,f)==(size_t)size);
  assert(luaL_loadbufferx(L,buf,(size_t)size,path,"b")==LUA_OK);
  fclose(f);free(buf);
}
int main(int argc,char **argv){
  assert(argc==3);
  Ledger ledger={0};
  lua_State *L=lua_newstate(tracked_alloc,&ledger,11);
  assert(L);
  load(L,argv[1]);
  assert(lua_pcall(L,0,LUA_MULTRET,0)==LUA_OK && lua_gettop(L)==1);
  lua_pushvalue(L,1);
  lua_pushcfunction(L,fail);
  assert(lua_pcall(L,1,2,0)==LUA_ERRRUN && lua_tointeger(L,-1)==123);
  lua_pop(L,1);
  lua_pushcfunction(L,grow);
  assert(lua_pcall(L,1,LUA_MULTRET,0)==LUA_OK && lua_gettop(L)==2);
  assert(lua_upvalueid(L,1,1) && lua_upvalueid(L,1,1)==lua_upvalueid(L,2,1));
  lua_gc(L,LUA_GCCOLLECT);
  lua_pushvalue(L,1);
  lua_pushinteger(L,3);
  assert(lua_pcall(L,1,1,0)==LUA_OK && lua_tointeger(L,-1)==42);
  lua_pop(L,1);
  lua_pushvalue(L,2);
  assert(lua_pcall(L,0,1,0)==LUA_OK && lua_tointeger(L,-1)==42);
  lua_pop(L,1);
  assert(!strcmp(lua_getupvalue(L,1,1),"x") && lua_tointeger(L,-1)==42);
  lua_pop(L,1);
  lua_pushinteger(L,99);assert(lua_setupvalue(L,1,1));
  lua_pushvalue(L,2);lua_call(L,0,1);
  assert(lua_tointeger(L,-1)==99);lua_pop(L,1);
  load(L,argv[2]);
  lua_call(L,0,2);
  assert(lua_upvalueid(L,3,1)!=lua_upvalueid(L,1,1));
  lua_upvaluejoin(L,4,1,1,1);
  lua_gc(L,LUA_GCCOLLECT);
  lua_call(L,0,1);
  assert(lua_tointeger(L,-1)==99);
  lua_close(L);
  assert(!ledger.live && !ledger.bytes);
  puts("M02-Lua two real closures, open stack move, callback unwind, join and GC OK");
}
