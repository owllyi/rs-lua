#define _POSIX_C_SOURCE 200809L
#include "alloc.h"
#include "lauxlib.h"
#include "lualib.h"
#include <stdio.h>
#include <unistd.h>

static void run(lua_State *L, const char *src) {
  int top=lua_gettop(L);
  int rc=luaL_loadbufferx(L,src,strlen(src),"=warning-test","t");
  if (!rc) rc=lua_pcall(L,0,LUA_MULTRET,0);
  if (rc) fprintf(stderr,"%s: %s\n",src,lua_tostring(L,-1));
  assert(rc==LUA_OK && lua_gettop(L)==top);
}

static void defaults(lua_State *L, int dump) {
  static const char expected[] =
    "Lua warning: enabled\n"
    "Lua warning: a2b\n"
    "Lua warning: part@off\n"
    "Lua warning: @offtail\n"
    "Lua warning: back\n"
    "Lua warning: \xff\n";
  FILE *capture=tmpfile();
  int saved=dup(STDERR_FILENO);
  assert(capture && saved>=0);
  fflush(stderr);
  assert(dup2(fileno(capture),STDERR_FILENO)>=0);

  /* A raw state starts with no callback. luaL_newstate enables warnings. */
  Ledger ledger={0};
  lua_State *raw=lua_newstate(tracked_alloc,&ledger,123);
  assert(raw);
  lua_warning(raw,"silent",0);
  lua_close(raw);
  assert(!ledger.bytes && !ledger.live);

  lua_warning(L,"enabled",0);
  run(L,"warn('a',2,'b'); warn('@unknown')");
  lua_warning(L,"part",1);
  lua_warning(L,"@off",0);  /* continuation, not control */
  run(L,"warn('@off','tail'); warn('@off'); warn('hidden'); warn('@unknown')");
  lua_State *child=lua_newthread(L);
  lua_warning(child,"also hidden",0);
  lua_warning(child,"@on",0);
  run(L,"warn('back')");
  lua_warning(child,"\xff",0);
  lua_pop(L,1);
  fflush(stderr);
  assert(dup2(saved,STDERR_FILENO)>=0);
  close(saved);

  char bytes[sizeof(expected)];
  rewind(capture);
  size_t n=fread(bytes,1,sizeof(bytes),capture);
  fclose(capture);
  if (dump) fwrite(bytes,1,n,stdout);
  assert(n==sizeof(expected)-1 && !memcmp(bytes,expected,n));
}

typedef struct {
  lua_State *L;
  int n;
  int more[10];
  char piece[10][32];
} Record;

static void record(void *ud, const char *msg, int more) {
  Record *r=ud;
  assert(r->n<10 && strlen(msg)<sizeof(r->piece[0]));
  r->more[r->n]=more;
  strcpy(r->piece[r->n++],msg);
}

static void change(void *ud, const char *msg, int more) {
  Record *r=ud;
  assert(!strcmp(msg,"change") && more);
  lua_setwarnf(r->L,record,r);
  assert(lua_checkstack(r->L,2000));
  lua_gc(r->L,LUA_GCCOLLECT);
}

static void fail(void *ud, const char *msg, int more) {
  lua_State *L=ud;
  assert(!strcmp(msg,"fail") && more);
  lua_pushinteger(L,12345);
  lua_error(L);
}

static void custom(lua_State *L) {
  Record r={.L=L};
  lua_State *child=lua_newthread(L);
  lua_setwarnf(child,record,&r);
  run(L,"assert(select('#',warn('a',42,1.0,'b\\0c'))==0); warn('@off')");
  assert(r.n==5 && !strcmp(r.piece[0],"a") && !strcmp(r.piece[1],"42"));
  assert(!strcmp(r.piece[2],"1.0") && !strcmp(r.piece[3],"b"));
  assert(!strcmp(r.piece[4],"@off"));
  for (int i=0; i<r.n; ++i) assert(r.more[i]==(i<3));
  run(L,"assert(not pcall(warn)); assert(not pcall(warn,'first',false)); "
        "assert(not pcall(warn,1,2,{}))");
  assert(r.n==5);  /* no partial delivery on a bad argument */
  lua_setwarnf(L,change,&r);
  run(L,"warn('change',23,'last')");
  assert(r.n==7 && !strcmp(r.piece[5],"23") && !strcmp(r.piece[6],"last"));
  assert(r.more[5] && !r.more[6]);
  lua_warning(child,"child",0);
  assert(r.n==8 && !strcmp(r.piece[7],"child"));
  lua_setwarnf(L,fail,L);
  run(L,"local ok,err=pcall(warn,'fail','skip'); assert(not ok and err==12345)");
  lua_setwarnf(child,NULL,NULL);
  run(L,"warn('disabled')");
  assert(r.n==8);
  lua_pop(L,1);
}

int main(int argc, char **argv) {
  lua_State *L=luaL_newstate();
  assert(L && luaopen_base(L)==1);
  lua_pop(L,1);
  defaults(L,argc>1 && !strcmp(argv[1],"--dump"));
  custom(L);
  assert(lua_gettop(L)==0);
  lua_close(L);
  puts("warning defaults=6 pieces=8 shared=ok callback-error=ok");
  return 0;
}
