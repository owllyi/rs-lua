/* Exercise nested writer guards at every outer block, including EOF. */
#include "alloc.h"
#include "lauxlib.h"
#include <stdio.h>

typedef struct {
  int at, calls, nested, propagate;
  const void *error;
} Trial;

static int inner_writer(lua_State *L,const void *p,size_t n,void *ud) {
  (void)p; (void)n;
  Trial *t=ud;
  if (++t->nested!=3) return 0;
  assert(lua_checkstack(L,2048));
  lua_gc(L,LUA_GCCOLLECT);
  lua_pushvalue(L,1);
  return lua_error(L);
}

static int inner(lua_State *L) {
  Trial *t=lua_touserdata(L,lua_upvalueindex(1));
  lua_dump(L,inner_writer,t,1);
  abort();
}

static int outer_writer(lua_State *L,const void *p,size_t n,void *ud) {
  (void)p; (void)n;
  Trial *t=ud;
  if (++t->calls!=t->at) return 0;
  int top=lua_gettop(L);
  lua_pushlightuserdata(L,t);
  lua_pushcclosure(L,inner,1);
  lua_pushvalue(L,1);
  lua_pushvalue(L,2);
  assert(lua_pcall(L,2,0,0)==LUA_ERRRUN);
  assert(t->nested==3 && lua_topointer(L,-1)==t->error);
  lua_gc(L,LUA_GCSTEP,(size_t)0);
  if (t->propagate) return lua_error(L);
  lua_pop(L,1);
  assert(lua_gettop(L)==top);
  return 0;
}

static int outer(lua_State *L) {
  Trial *t=lua_touserdata(L,lua_upvalueindex(1));
  assert(lua_dump(L,outer_writer,t,0)==0);
  assert(lua_gettop(L)==2);
  return 0;
}

static void run(int mode) {
  Ledger mem={0};
  lua_State *L=lua_newstate(tracked_alloc,&mem,91);
  assert(L);
  lua_gc(L,mode);
  assert(luaL_loadstring(L,"local a='shared';return function() return a,'shared' end")==LUA_OK);
  int total=0;
  for(int at=0;at<=total;at++) {
    for(int propagate=0;propagate<=(at!=0);propagate++) {
      Trial t={.at=at,.propagate=propagate};
      lua_pushlightuserdata(L,&t);
      lua_pushcclosure(L,outer,1);
      lua_newtable(L);
      t.error=lua_topointer(L,-1);
      lua_pushvalue(L,1);
      int status=lua_pcall(L,2,0,0);
      if(!at) total=t.calls;
      assert(total>0 && t.calls==(propagate?at:total));
      if(propagate) {
        assert(status==LUA_ERRRUN && lua_topointer(L,-1)==t.error);
        lua_pop(L,1);
      } else assert(status==LUA_OK);
      assert(lua_gettop(L)==1 && lua_isfunction(L,1));
    }
  }
  lua_close(L);
  assert(!mem.live && !mem.bytes);
  printf("mode %d: %d nested writer recoveries and rethrows OK\n",mode,2*total);
}

int main(void) {
  run(LUA_GCINC);
  run(LUA_GCGEN);
}
