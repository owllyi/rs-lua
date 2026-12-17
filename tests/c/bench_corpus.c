#define _POSIX_C_SOURCE 200809L
#include "lua.h"
#include "lauxlib.h"
#include <assert.h>
#include <stdio.h>
#include <stdlib.h>
#include <stdint.h>
#include <string.h>
#include <time.h>

typedef struct {const char *name; char *buf, *src; size_t len;} Input;
static int64_t ns(void) {
  struct timespec t;
  assert(clock_gettime(CLOCK_PROCESS_CPUTIME_ID, &t) == 0);
  return (int64_t)t.tv_sec*1000000000 + t.tv_nsec;
}
static Input read_input(const char *name) {
  FILE *f=fopen(name,"rb");assert(f);
  assert(!fseek(f,0,SEEK_END));long n=ftell(f);rewind(f);
  assert(n>0);
  char *buf=malloc(n);assert(buf);
  assert(fread(buf,1,n,f)==(size_t)n);
  fclose(f);
  char *p=buf, *end=buf+n;
  if (n>=3 && !memcmp(p,"\xef\xbb\xbf",3)) p+=3;
  if (p<end && *p=='#') while(p<end && *p!='\n') p++;
  return (Input){name,buf,p,(size_t)(end-p)};
}
static int digest(lua_State *L,const void *buf,size_t n,void *data) {
  (void)L;
  uint64_t *hash=data;
  for(size_t i=0;i<n;i++) *hash=(*hash^((const unsigned char *)buf)[i])*1099511628211ULL;
  return 0;
}
static void pass(lua_State *L,const Input *in,int n,int binary,uint64_t *hash) {
  for (int i=0;i<n;i++) {
    const Input *src=&in[i];
    int status=luaL_loadbufferx(L,src->src,src->len,src->name,binary?"b":"t");
    if(status!=LUA_OK){fprintf(stderr,"load failed %s (%d)\n",src->name,status);abort();}
    assert(lua_isfunction(L,-1));
    if(hash) assert(!lua_dump(L,digest,hash,0));
    lua_pop(L,1);
  }
  assert(lua_gettop(L)==0);
  lua_gc(L,LUA_GCCOLLECT);
}
int main(int argc,char **argv) {
  assert(argc>3);
  int binary=atoi(argv[1]),count=atoi(argv[2]),n=argc-3;
  Input *in=calloc(n,sizeof(Input));assert(in);
  for(int i=0;i<n;i++) in[i]=read_input(argv[i+3]);
  lua_State *L=luaL_newstate();assert(L);
  uint64_t hash=14695981039346656037ULL;
  pass(L,in,n,binary,&hash);
  int64_t t=ns();
  for(int i=0;i<count;i++) pass(L,in,n,binary,NULL);
  t=ns()-t;
  printf("%llu %lld\n",(unsigned long long)hash,(long long)t);
  lua_close(L);
  for(int i=0;i<n;i++) free(in[i].buf);
  free(in);
}
