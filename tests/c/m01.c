#include "alloc.h"
#include <stdio.h>

static int released;
static void *release(void *ud,void *p,size_t old,size_t size) {
  assert(ud==&released && p && !size && old==129);
  ++released;
  free(p);
  return NULL;
}
static const char *external(lua_State *L) {
  char *p=malloc(129);
  assert(p);
  memset(p,'a',128);
  p[8]=p[128]=0;
  const char *data=lua_pushexternalstring(L,p,128,release,&released);
  assert(data==p);
  return data;
}
static int oom(lua_State *L) {
  external(L);
  return 1;
}
static int join(lua_State *L) {
  lua_concat(L,lua_gettop(L));
  return 1;
}
int main(void) {
  Ledger ledger={0};
  lua_State *L=lua_newstate(tracked_alloc,&ledger,123);
  assert(L);
  const char bytes[]={'f',0,'o'};
  const char *first=lua_pushlstring(L,bytes,3);
  assert(first && !memcmp(first,bytes,3) && !first[3]);
  assert(lua_pushlstring(L,bytes,3)==first);
  assert(lua_pushlstring(L,NULL,0)[0]=='\0');
  assert(lua_pushstring(L,NULL)==NULL && lua_isnil(L,-1));
  assert(lua_rawlen(L,1)==3 && lua_rawlen(L,-1)==0);
  assert(lua_checkstack(L,240));
  for(int i=0;i<200;++i) {
    char value[24];
    snprintf(value,sizeof(value),"short%03d",i);
    lua_pushstring(L,value);
  }
  const char *p=external(L);
  size_t len=0;
  lua_gc(L,LUA_GCCOLLECT);
  assert(lua_tolstring(L,-1,&len)==p && len==128 && p[8]==0 && !released);
  assert(lua_tolstring(L,1,NULL)==first);
  lua_settop(L,1);
  lua_gc(L,LUA_GCCOLLECT);
  lua_gc(L,LUA_GCCOLLECT);
  assert(released==1 && lua_pushlstring(L,bytes,3)==first);
  lua_pushcfunction(L,oom);
  /* The C reference needs a spare CallInfo before simulating header OOM. */
  assert(lua_pcall(L,0,1,0)==LUA_OK);
  lua_pop(L,1);
  lua_gc(L,LUA_GCCOLLECT);
  assert(released==2);
  lua_pushcfunction(L,oom);
  ledger.fail_at=ledger.allocations+1;
  assert(lua_pcall(L,0,1,0)==LUA_ERRMEM);
  ledger.fail_at=0;
  assert(released==3 && lua_type(L,-1)==LUA_TSTRING);
  assert(strcmp(lua_tostring(L,-1),"not enough memory")==0);
  lua_pop(L,1);
  lua_settop(L,0);
  lua_concat(L,0);
  assert(lua_rawlen(L,1)==0);
  lua_pushinteger(L,7);
  lua_concat(L,1);
  assert(lua_isinteger(L,2));
  lua_pushlstring(L,bytes,3);
  lua_concat(L,3);
  assert(lua_rawlen(L,1)==4 && !memcmp(lua_tostring(L,1),"7f\0o",4));
  const char *longtext=external(L);
  lua_pushstring(L,"");
  lua_concat(L,2);
  assert(lua_tolstring(L,-1,NULL)==longtext);
  lua_pushcfunction(L,join);
  lua_pushvalue(L,2);lua_pushvalue(L,2);
  ledger.fail_at=ledger.allocations+1;
  assert(lua_pcall(L,2,1,0)==LUA_ERRMEM);
  ledger.fail_at=0;
  lua_pop(L,1);
  lua_pushcfunction(L,join);
  lua_pushvalue(L,2);lua_pushvalue(L,2);
  assert(lua_pcall(L,2,1,0)==LUA_OK && lua_rawlen(L,-1)==256);
  assert(!memcmp(lua_tostring(L,-1)+128,longtext,128));
  /* Length accounting includes converted operands and embedded zeros
   * on both sides of the short-string boundary. */
  for (size_t n=34; n<=36; n++) {
    char piece[36];
    memset(piece, 'a', sizeof piece);
    piece[7]=0;
    lua_settop(L,0);
    lua_pushinteger(L,-17);
    lua_pushlstring(L,piece,n);
    lua_pushinteger(L,42);
    lua_concat(L,3);
    const char *result=lua_tolstring(L,1,&len);
    assert(len==n+5 && !memcmp(result,"-17",3));
    assert(!memcmp(result+3,piece,n) && !memcmp(result+3+n,"42",3));
  }
  lua_close(L);
  assert(released==4 && !ledger.live && !ledger.bytes);
  puts("M01 intern, NUL, external lifetime, OOM, cleanup OK");
}
