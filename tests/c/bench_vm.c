#define _POSIX_C_SOURCE 200809L
#include "lua.h"
#include "lauxlib.h"
#include <assert.h>
#include <time.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

static int64_t ns(void) {
  struct timespec now;
  if(clock_gettime(CLOCK_PROCESS_CPUTIME_ID,&now)) abort();
  return now.tv_sec*1000000000LL+now.tv_nsec;
}
/* Test host setup for the metatable workloads only. Both engines use
 * the same C API call. No standard libraries are required here. */
static int setmeta(lua_State *L) {
  assert(lua_gettop(L)==2);
  lua_setmetatable(L,1);
  return 1;
}
int main(int argc,char **argv) {
  assert(argc==3);
  lua_State *L=luaL_newstate();
  if (argv[2][0]=='m') lua_register(L,"setmetatable",setmeta);
  FILE *in=fopen(argv[1],"rb");assert(in);
  fseek(in,0,SEEK_END);long n=ftell(in);rewind(in);
  char *b=malloc(n);
  assert(n>0 && b && fread(b,1,(size_t)n,in)==(size_t)n);
  fclose(in);
  assert(L && luaL_loadbufferx(L,b,(size_t)n,argv[1],"b")==LUA_OK);
  free(b);
  int64_t start=ns();
  int rc=lua_pcall(L,0,LUA_MULTRET,0);
  if(rc!=LUA_OK){fprintf(stderr,"status %d %s\n",rc,lua_tostring(L,-1));return 1;}
  int64_t elapsed=ns()-start;
  assert(lua_gettop(L)==1 && lua_isnumber(L,1));
  if(!lua_isinteger(L,1)) printf("%a %lld\n",lua_tonumber(L,1),(long long)elapsed);
  else printf("%lld %lld\n",(long long)lua_tointeger(L,1),(long long)elapsed);
  lua_close(L);
}
