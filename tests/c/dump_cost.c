#include "lauxlib.h"
#include <assert.h>
#include <stdio.h>
#include <time.h>
static int count(lua_State *L,const void *p,size_t n,void *ud) {
  (void)L; (void)p;
  *(size_t *)ud+=n;
  return 0;
}
int main(void) {
  lua_State *L=luaL_newstate();
  assert(L);
  assert(luaL_loadstring(L,"local x='a\\0b'; return function(y) return x,y,'a\\0b',3.25,123456 end")==0);
  size_t bytes=0;
  clock_t start=clock();
  for(int i=0;i<50000;i++) assert(lua_dump(L,count,&bytes,i%2)==0);
  printf("%zu %.6f\n",bytes,(double)(clock()-start)/CLOCKS_PER_SEC);
  lua_close(L);
}
