#define _POSIX_C_SOURCE 200809L
#include "lua.h"
#include <stdint.h>
#include <stdlib.h>
#include <stdio.h>
#include <assert.h>
#include <time.h>

static void *alloc(void *ud,void *ptr,size_t prev,size_t n) {
  (void)ud; (void)prev;
  if (n) return realloc(ptr,n);
  free(ptr);
  return NULL;
}

static int ok(lua_State *L) { lua_pushinteger(L,42); return 1; }
static int fail(lua_State *L) { lua_pushinteger(L,42); return lua_error(L); }
static int nested(lua_State *L) {
  lua_pushcfunction(L,fail);
  if (lua_pcall(L,0,1,0) != LUA_ERRRUN) abort();
  return lua_error(L);
}

static int64_t run(lua_State *L,int mode,int count) {
  int64_t sum=0;
  lua_CFunction f[]={NULL,ok,fail,nested};
  int expect=mode>1 ? LUA_ERRRUN : LUA_OK;
  for (int i=0;i<count;++i) {
    if (mode==0) lua_pushinteger(L,42);
    else {
      lua_pushcfunction(L,f[mode]);
      if (lua_pcall(L,0,1,0)!=expect) abort();
    }
    sum+=lua_tointeger(L,-1);
    lua_pop(L,1);
  }
  assert(sum==42LL*count && lua_gettop(L)==0);
  return sum;
}
static int64_t ns(void) {
  struct timespec t;
  if(clock_gettime(CLOCK_PROCESS_CPUTIME_ID,&t)) abort();
  return t.tv_sec*1000000000LL+t.tv_nsec;
}

int main(int argc,char **argv) {
  assert(argc==3);
  int mode=atoi(argv[1]),count=atoi(argv[2]);
  assert(mode>=0 && mode<=3 && count>0);
  lua_State *L=lua_newstate(alloc,NULL,123u);
  assert(L);
  run(L,mode,count/20);
  int64_t start=ns();
  int64_t result=run(L,mode,count);
  int64_t elapsed=ns()-start;
  lua_close(L);
  printf("%lld %lld\n",(long long)result,(long long)elapsed);
}
