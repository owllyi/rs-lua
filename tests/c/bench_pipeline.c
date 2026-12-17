#define _POSIX_C_SOURCE 200809L
#include "lua.h"
#include "lauxlib.h"
#include <assert.h>
#include <stdio.h>
#include <stdint.h>
#include <stdlib.h>
#include <time.h>

static int64_t ns(void) {
  struct timespec ts;
  if (clock_gettime(CLOCK_PROCESS_CPUTIME_ID,&ts)) abort();
  return ts.tv_sec*1000000000LL+ts.tv_nsec;
}
static int64_t run(lua_State *L,const char *input,size_t len,int mode,int count) {
  int64_t sum=0;
  int base=lua_gettop(L);
  for(int i=0;i<count;i++){
    if(mode==2)lua_pushvalue(L,1);
    else assert(luaL_loadbufferx(L,input,len,"=pipeline",mode==1?"b":"t")==LUA_OK);
    if(mode>=2) {
      assert(lua_pcall(L,0,1,0)==LUA_OK);
      sum+=lua_tointeger(L,-1);
    } else sum+=lua_isfunction(L,-1);
    lua_pop(L,1);
  }
  assert(lua_gettop(L)==base && sum==(mode>=2?42LL:1LL)*count);
  return sum;
}
int main(int argc,char **argv) {
  assert(argc==4);
  FILE *f=fopen(argv[1],"rb");assert(f);
  fseek(f,0,SEEK_END);long size=ftell(f);rewind(f);
  char *buf=malloc(size);assert(buf && size>0);
  assert(fread(buf,1,size,f)==(size_t)size);fclose(f);
  int mode=atoi(argv[2]),count=atoi(argv[3]);
  lua_State *L=luaL_newstate();assert(L);
  if(mode==2)assert(luaL_loadbufferx(L,buf,size,"=pipeline","b")==LUA_OK);
  run(L,buf,size,mode,count/20);
  int64_t t=ns();
  int64_t got=run(L,buf,size,mode,count);
  t=ns()-t;
  printf("%lld %lld\n",(long long)got,(long long)t);
  free(buf);
  lua_close(L);
}
