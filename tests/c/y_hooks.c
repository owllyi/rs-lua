#include "alloc.h"
#include "lauxlib.h"
#include <stdio.h>

static int events, suspended, returned, mode;
static void pause_hook(lua_State *T, lua_Debug *ar) {
  assert(ar->event==LUA_HOOKLINE || ar->event==LUA_HOOKCOUNT);
  assert(lua_getinfo(T,"l",ar));
  printf("%d/%d/%d/%d\n",mode,++events,ar->event,ar->currentline);
  if (events%3==1 && lua_status(T)==LUA_OK) {
    assert(lua_isyieldable(T));
    suspended++;
    assert(lua_yield(T,0)==0);
    assert(lua_status(T)==LUA_YIELD);
    returned++;
  }
}

static void run(lua_State *L,int mask) {
  mode=mask;events=suspended=returned=0;
  lua_State *T=lua_newthread(L);
  assert(luaL_loadstring(T,"local function inc(i)\n return i+1\nend\n"
      "local s=0\nfor i=1,10 do\n  s=s+inc(i)\nend\nreturn s,42")==LUA_OK);
  lua_sethook(T,pause_hook,mask,3);
  int n=0,count=0,rc=lua_resume(T,L,0,&n);
  while(rc==LUA_YIELD){
    assert(n==0 && ++count<=200 && count==suspended && count==returned);
    lua_gc(L,LUA_GCCOLLECT);
    assert(lua_checkstack(T,1000+count*100));
    lua_pushinteger(T,88);
    rc=lua_resume(T,L,1,&n);  /* Discarded by the hook resume path. */
  }
  assert(rc==LUA_OK && n==2 && count>0 && lua_tointeger(T,1)==65 && lua_tointeger(T,2)==42);
  printf("%d events %d yields %d\n",mask,events,count);
  lua_pop(L,1);
  lua_gc(L,LUA_GCCOLLECT);
}

int main(void) {
  Ledger a={0};lua_State *L=lua_newstate(tracked_alloc,&a,51);assert(L);
  run(L,LUA_MASKLINE);run(L,LUA_MASKCOUNT);run(L,LUA_MASKCOUNT|LUA_MASKLINE);
  lua_close(L);assert(!a.live&&!a.bytes);
}
