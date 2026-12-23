#include "lauxlib.h"
#include <assert.h>
#include <stdio.h>
#include <stdint.h>
#include <string.h>
static int calls, stop, strip;
static int write_block(lua_State *L,const void *p,size_t n,void *ud) {
  (void)ud;
  ++calls;
  assert(lua_gettop(L)==2 && lua_istable(L,-1));
  if (calls==stop) return 71;
  if (calls==-stop) return luaL_error(L,"writer exception");
  if (!stop) {
    const unsigned char *s=p;
    uint32_t hash=0;
    for(size_t i=0;i<n;i++) hash=hash*31+s[i];
    printf("%d %zu %u %d\n",calls,n,hash,p==NULL);
    if (calls%7==0) {
      assert(lua_checkstack(L,1000));
      lua_gc(L,LUA_GCCOLLECT);
    }
  }
  return 0;
}
static int probe(lua_State *L) {
  int status=lua_dump(L,write_block,NULL,strip);
  assert(status==(stop ? 71 : 0));
  assert(lua_gettop(L)==1 && lua_isfunction(L,1));
  return 0;
}
static void check(lua_State *L,const char *source) {
  assert(luaL_loadstring(L,source)==0);
  for(strip=0;strip<=1;strip++) {
    int total=0;
    for(stop=0;stop<=total;stop++) {
      for(int j=0;j<=(stop>0);j++) {
        if(j) stop=-stop;
        calls=0;
        lua_pushcfunction(L,probe);
        lua_pushvalue(L,1);
        int status=lua_pcall(L,1,0,0);
        if(!stop) total=calls;
        if(stop<0) {
          assert(status==LUA_ERRRUN && strstr(lua_tostring(L,-1),"writer exception"));
          lua_pop(L,1);
          stop=-stop;
        } else assert(status==LUA_OK);
        assert(calls==(stop ? stop : total));
      }
    }
  }
  lua_pop(L,1);
}
int main(void) {
  lua_State *L=luaL_newstate();
  assert(L);
  check(L,"local x='a\\0b'; return function(y) return x,y,'a\\0b',3.25,123456 end");
  /* Grow the auxiliary table and reuse early IDs in a child. */
  check(L,"local a={'a','b','c','d','e','f','g','h','i'}; "
          "return function() return 'a','d','e','i',a end");
  /* Stripped output with no string registrations still ends with EOF. */
  check(L,"return 42");
  lua_close(L);
}
