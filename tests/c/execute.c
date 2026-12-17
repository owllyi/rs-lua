#include "lauxlib.h"
#include <assert.h>
#include <stdio.h>
#include <stdlib.h>

static void dump(lua_State *L,int i) {
  int type=lua_type(L,i);
  printf("%d ",type);
  switch(type) {
    case LUA_TSTRING: {
      size_t len;
      const unsigned char *b=(const unsigned char *)lua_tolstring(L,i,&len);
      for(size_t j=0;j<len;j++)printf("%02x",b[j]);
      break;
    }
    case LUA_TNUMBER:
      if(lua_isinteger(L,i))printf("%lld",(long long)lua_tointeger(L,i));
      else printf("%a",lua_tonumber(L,i));
      break;
    case LUA_TBOOLEAN:printf("%d",lua_toboolean(L,i));break;
    case LUA_TNIL:break;
    default:abort();
  }
  putchar('\n');
}
int main(int argc,char **argv) {
  assert(argc>=2 && argc<=4);
  FILE *src=fopen(argv[1],"rb");assert(src);
  fseek(src,0,SEEK_END);long n=ftell(src);assert(n>=0);rewind(src);
  char *buf=malloc(n+1);assert(buf);
  assert(fread(buf,1,(size_t)n,src)==(size_t)n);fclose(src);
  lua_State *L=luaL_newstate();assert(L);
  int status=luaL_loadbufferx(L,buf,(size_t)n,"=probe",argc==2?"t":"b");
  free(buf);
  if(status==LUA_OK){
    int count=argc==2?0:atoi(argv[2]);
    assert(count>=0 && count<=10000 && lua_checkstack(L,count+4));
    for (int i=1;i<=count;i++) {
      if (i%3==0) lua_pushnil(L);
      else lua_pushinteger(L,i*17);
    }
    status=lua_pcall(L,count,LUA_MULTRET,0);
  }
  printf("%d %d\n",status,lua_gettop(L));
  if(status==LUA_OK){
    for(int i=1;i<=lua_gettop(L);i++)dump(L,i);
  } else {
    assert(lua_type(L,-1)==LUA_TSTRING);
    puts(lua_tostring(L,-1));
  }
  if(argc==4) {
    lua_pushglobaltable(L);
    lua_getfield(L,-1,argv[3]);
    dump(L,-1);
  }
  lua_close(L);
}
