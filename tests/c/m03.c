#include "alloc.h"
#include <stdio.h>
static int hold(lua_State *L) {
  lua_pushvalue(L,lua_upvalueindex(1));
  return 1;
}
static void account(lua_State *L, Ledger *ledger) {
  size_t size=1024u*(size_t)lua_gc(L,LUA_GCCOUNT)+(size_t)lua_gc(L,LUA_GCCOUNTB);
  assert(size==ledger->bytes);
}
int main(void) {
  Ledger ledger={0};
  lua_State *L=lua_newstate(tracked_alloc,&ledger,11);
  assert(L);
  account(L,&ledger);
  lua_gc(L,LUA_GCSTOP);
  assert(!lua_gc(L,LUA_GCISRUNNING));
  lua_newtable(L);
  lua_pushnil(L); lua_pushcclosure(L,hold,1);
  for(int i=0;i<120;i++){
    char buf[48];
    snprintf(buf,sizeof(buf),"value-%03d",i);
    lua_gc(L,LUA_GCSTEP,(size_t)0);
    lua_pushstring(L,buf);
    lua_pushvalue(L,-1);
    assert(lua_setupvalue(L,2,1));
    lua_rawseti(L,1,i+1);
    lua_gc(L,LUA_GCSTEP,(size_t)0);
    assert(!lua_gc(L,LUA_GCISRUNNING));
    account(L,&ledger);
    lua_pushvalue(L,2);
    assert(lua_pcall(L,0,1,0)==LUA_OK);
    assert(!strcmp(lua_tostring(L,-1),buf));
    lua_pop(L,1);
  }
  lua_gc(L,LUA_GCRESTART);
  assert(lua_gc(L,LUA_GCISRUNNING));
  lua_gc(L,LUA_GCCOLLECT);
  for(int i=0;i<120;i++){
    char buf[48];
    snprintf(buf,sizeof(buf),"value-%03d",i);
    assert(lua_rawgeti(L,1,i+1)==LUA_TSTRING);
    assert(!strcmp(buf,lua_tostring(L,-1)));
    lua_pop(L,1);
  }
  lua_settop(L,0);
  lua_gc(L,LUA_GCCOLLECT);
  account(L,&ledger);
  lua_close(L);
  assert(!ledger.live && !ledger.bytes);
  /* Close at different points of a cycle, including a detached sweep list. */
  for (int n=0;n<40;n++) {
    Ledger trial={0};
    L=lua_newstate(tracked_alloc,&trial,16);
    assert(L);
    lua_gc(L,LUA_GCSTOP);
    lua_newtable(L);
    for(int i=0;i<32;++i) {
      char str[20];
      snprintf(str,sizeof(str),"key%d",i);
      lua_pushstring(L,str);
      lua_rawseti(L,1,i+1);
    }
    lua_pop(L,1);
    for(int i=0;i<n;i++) lua_gc(L,LUA_GCSTEP,(size_t)0);
    assert(!strcmp(lua_pushliteral(L,"key3"),"key3"));
    lua_gc(L,LUA_GCSTEP,(size_t)0);
    assert(!strcmp(lua_tostring(L,-1),"key3"));
    account(L,&trial);
    lua_close(L);
    assert(!trial.live && !trial.bytes);
  }
  puts("M03 incremental mutation, roots, accounting, stop and restart OK");
}
