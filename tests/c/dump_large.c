/* Save both variants for exact comparison outside the timed counting loop. */
#include "lauxlib.h"
#include <assert.h>
#include <stdio.h>
#include <string.h>
#include <time.h>

typedef struct { size_t bytes, calls; FILE *file; } Output;
static int write_part(lua_State *L,const void *p,size_t n,void *ud) {
  (void)L;
  Output *o=ud;
  if(n && o->file) assert(fwrite(p,1,n,o->file)==n);
  o->bytes+=n;
  o->calls++;
  return 0;
}

int main(int argc,char **argv) {
  assert(argc==3);
  lua_State *L=luaL_newstate();
  assert(L);
  enum { lines=12000, rounds=1000 };
  static char source[lines*6+64]="local x=0\n";
  char *end=source+strlen(source);
  for(int i=0;i<lines;i++,end+=6) memcpy(end,"x=x+1\n",6);
  strcpy(end,"return x");
  assert(luaL_loadbuffer(L,source,strlen(source),"=large")==0);
  for(int strip=0;strip<=1;strip++) {
    Output sample={.file=fopen(argv[1+strip],"wb")};
    assert(sample.file);
    assert(lua_dump(L,write_part,&sample,strip)==0);
    assert(fclose(sample.file)==0);
    assert(luaL_loadfile(L,argv[1+strip])==0);
    lua_call(L,0,1);
    assert(lua_tointeger(L,-1)==lines);
    lua_pop(L,1);
    Output measured={0};
    clock_t start=clock();
    for(int i=0;i<rounds;i++) assert(lua_dump(L,write_part,&measured,strip)==0);
    double ms=1000.0*(clock()-start)/CLOCKS_PER_SEC;
    assert(measured.bytes==sample.bytes*rounds && measured.calls==sample.calls*rounds);
    printf("%d %zu %zu %.3f\n",strip,sample.bytes,sample.calls,ms);
  }
  lua_close(L);
}
