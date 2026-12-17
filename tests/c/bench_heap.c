#define _POSIX_C_SOURCE 200809L
#include "lua.h"
#include <stdlib.h>
#include <time.h>
#include <stdio.h>
#include <stdint.h>
#include <assert.h>
#include <string.h>

static void *alloc(void *ud,void *p,size_t old,size_t size) {
  (void)ud; (void)old;
  if (size) return realloc(p,size);
  free(p);
  return NULL;
}
static int64_t ns(void) {
  struct timespec ts;
  if(clock_gettime(CLOCK_PROCESS_CPUTIME_ID,&ts)) abort();
  return ts.tv_sec*1000000000LL+ts.tv_nsec;
}
static int64_t run(lua_State *L,int mode,int n) {
  int64_t sum=0;
  const int block=4096;
  if (mode==4) {
    for (int i=0;i<n;i++) {
      int key=(i*17 & (block-1))+1;
      if (lua_rawgeti(L,1,key)!=LUA_TNUMBER) abort();
      sum+=lua_tointeger(L,-1);
      lua_pop(L,1);
    }
  } else if (mode==5) {
    for (int i=0;i<n;i++) {
      int key=(i*17 & (block-1))+1;
      lua_pushinteger(L,i);
      lua_rawseti(L,1,key);
    }
    lua_rawgeti(L,1,1);
    sum=lua_tointeger(L,-1);
    assert(sum==((n-1)/block)*block);
    lua_pop(L,1);
  } else if (mode==0 || mode==1) {
    for (int i=0;i<n;i++) {
      int key=(i*17 & (block-1))+1;
      if (mode) key=-key;
      lua_pushinteger(L,i);
      lua_rawseti(L,1,key);
      if(lua_rawgeti(L,1,key)!=LUA_TNUMBER) abort();
      sum+=lua_tointeger(L,-1);
      lua_pop(L,1);
    }
    assert(sum==(int64_t)n*(n-1)/2);
  } else if (mode==2) {
    const char *ptr=lua_pushliteral(L,"ordinary-key");
    for (int i=0;i<n;i++) {
      const char *q=lua_pushliteral(L,"ordinary-key");
      if (ptr!=q) abort();
      sum+=lua_rawlen(L,-1);
      lua_pop(L,1);
    }
    lua_pop(L,1);
    assert(sum==(int64_t)n*12);
  } else {
    for (int i=0;i<n;i++) {
      lua_createtable(L,2,0);
      lua_pushvalue(L,-1);
      lua_rawseti(L,-2,1);
      lua_pushinteger(L,i);
      lua_rawseti(L,-2,2);
      sum+=lua_rawlen(L,-1);
      lua_pop(L,1);
      if(i%256==255) lua_gc(L,LUA_GCCOLLECT);
    }
    lua_gc(L,LUA_GCCOLLECT);
    assert(sum==2LL*n);
  }
  assert(lua_gettop(L)==1);
  return sum;
}

int main(int argc,char **argv){
  assert(argc==3);
  int mode=atoi(argv[1]), n=atoi(argv[2]);
  lua_State *L=lua_newstate(alloc,NULL,12);
  assert(L);
  lua_newtable(L);
  if(mode==4 || mode==5) {
    for(int k=1;k<=4096;k++){lua_pushinteger(L,k);lua_rawseti(L,1,k);}
  }
  run(L,mode,n/20);
  int64_t t=ns();
  int64_t out=run(L,mode,n);
  t=ns()-t;
  lua_close(L);
  printf("%lld %lld\n",(long long)out,(long long)t);
}
