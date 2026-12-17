#include "alloc.h"
#include "lauxlib.h"
#include <stdio.h>

typedef struct { const char *bytes; size_t size, pos; int ended, stop; } IO;
static const char *piece(lua_State *L,void *ud,size_t *n) {
  (void)L;
  IO *r=ud;
  const char *p=r->bytes+r->pos;
  *n=r->size-r->pos;
  if(*n>7)*n=7;
  r->pos+=*n;
  return *n?p:NULL;
}
static const char *broken(lua_State *L,void *ud,size_t *n) {
  (void)ud;(void)n;
  lua_pushinteger(L,71);lua_error(L);
  abort();
}
static int writer(lua_State *L,const void *p,size_t n,void *ud) {
  IO *w=ud;
  if (w->stop) return 17;
  if (!p) { assert(!n);++w->ended;return 0; }
  if (!w->pos) {lua_pushinteger(L,123);lua_gc(L,LUA_GCCOLLECT);}
  assert(w->pos+n<=w->size);
  assert(!memcmp(w->bytes+w->pos,p,n));
  w->pos+=n;
  return 0;
}
static IO input(char *name) {
  FILE *f=fopen(name,"rb");
  assert(f);
  fseek(f,0,SEEK_END);long size=ftell(f);rewind(f);
  assert(size>0);
  char *p=malloc(size);assert(p && fread(p,1,size,f)==(size_t)size);
  fclose(f);
  return (IO){.bytes=p,.size=(size_t)size};
}
static size_t trial(IO full,size_t fail) {
  Ledger l={0};
  lua_State *L=lua_newstate(tracked_alloc,&l,12);
  assert(L);
  size_t base=l.allocations;
  if(fail)l.fail_at=base+fail;
  int rc=luaL_loadbufferx(L,full.bytes,full.size,"@b03","b");
  if (rc!=LUA_OK) {
    assert(fail && rc==LUA_ERRMEM && lua_type(L,-1)==LUA_TSTRING);
    l.fail_at=0;
    lua_pop(L,1);
    assert(luaL_loadbufferx(L,full.bytes,full.size,"@b03","b")==LUA_OK);
  }
  assert(lua_gettop(L)==1 && lua_isfunction(L,1));
  size_t used=l.allocations-base;
  lua_close(L);
  assert(!l.bytes && !l.live);
  return used;
}

static void corpus(int argc,char **argv) {
  assert(argc>0 && argc%3==0);
  lua_State *L=luaL_newstate();assert(L);
  for(int i=0;i<argc;i+=3){
    IO pair[3]={input(argv[i]),input(argv[i+1]),input(argv[i+2])};
    for(int src=0;src<2;src++){
      IO *in=&pair[src];
      assert(luaL_loadbufferx(L,in->bytes,in->size,"@corpus","b")==LUA_OK);
      for(int strip=0;strip<2;strip++){
        IO w=pair[strip?1:src*2];
        assert(!lua_dump(L,writer,&w,strip));
        assert(w.ended==1 && w.pos==w.size && lua_gettop(L)==1);
      }
      lua_pop(L,1);
    }
    free((void *)pair[0].bytes);free((void *)pair[1].bytes);free((void *)pair[2].bytes);
  }
  lua_close(L);
  printf("B03 %d source pairs, %d exact host binary round-trips OK\n",argc/3,argc/3*4);
}

int main(int argc,char **argv) {
  if(argc>1 && !strcmp(argv[1],"--corpus")) {corpus(argc-2,argv+2);return 0;}
  assert(argc==3);
  IO full=input(argv[1]),small=input(argv[2]);
  size_t n=trial(full,0);
  for(size_t i=1;i<=n;i++) trial(full,i);
  lua_State *L=luaL_newstate();
  assert(L);
  assert(lua_load(L,broken,NULL,"@b03","b")==LUA_ERRRUN);
  assert(lua_tointeger(L,-1)==71);lua_pop(L,1);
  IO reader=full;
  assert(lua_load(L,piece,&reader,"@b03","b")==LUA_OK);
  assert(reader.pos==reader.size && lua_gettop(L)==1 && lua_isfunction(L,1));
  assert(!lua_iscfunction(L,1));
  const char *name=lua_getupvalue(L,1,1);
  assert(name && !strcmp(name,"_ENV") && lua_istable(L,-1));
  lua_pushglobaltable(L);
  assert(lua_rawequal(L,-1,-2));
  lua_pop(L,2);
  IO stopped=full;
  stopped.stop=1;
  assert(lua_dump(L,writer,&stopped,0)==17 && !stopped.ended);
  for(int strip=0;strip<=1;strip++) {
    IO w=strip?small:full;
    assert(lua_dump(L,writer,&w,strip)==0);
    assert(w.ended==1 && w.pos==w.size && lua_gettop(L)==1);
  }
  lua_close(L);
  free((void *)full.bytes);free((void *)small.bytes);
  puts("B03 streaming reader, writer errors, closure dump, OOM and retry OK");
}
