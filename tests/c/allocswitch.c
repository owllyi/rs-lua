#include "alloc.h"
#include "lauxlib.h"
#include <stdio.h>

typedef struct { Ledger *a; int count; } Hook;
static void *other(void *ud,void *p,size_t old,size_t n) {
  Hook *h=ud;h->count++;
  return tracked_alloc(h->a,p,old,n);
}
int main(void) {
  assert(!strcmp(lua_ident,"$LuaVersion: " LUA_COPYRIGHT " $$LuaAuthors: " LUA_AUTHORS " $"));
  void *ud=NULL;
  lua_State *L=luaL_newstate();assert(L);
  assert(lua_getallocf(L,&ud)==luaL_alloc && !ud);
  assert(lua_atpanic(L,NULL)!=NULL);lua_close(L);
  void *p=luaL_alloc(NULL,NULL,0,27);assert(p);
  p=luaL_alloc(NULL,p,27,321);assert(p);
  assert(!luaL_alloc(NULL,p,321,0));
  Ledger a={0};Hook h={&a,0};
  L=lua_newstate(tracked_alloc,&a,12345);assert(L);
  lua_State *T=lua_newthread(L);
  lua_State *U=lua_newthread(T);
  lua_setallocf(U,other,&h);
  assert(lua_getallocf(L,&ud)==other && ud==&h);
  assert(lua_getallocf(T,NULL)==other && lua_getallocf(U,NULL)==other);
  lua_newtable(L);int n=h.count;assert(n>0);
  assert(lua_checkstack(T,4096) && h.count>n);
  lua_setallocf(T,tracked_alloc,&a);n=h.count;
  assert(lua_getallocf(U,&ud)==tracked_alloc && ud==&a);
  lua_newuserdatauv(U,99,1);
  lua_gc(T,LUA_GCCOLLECT);assert(h.count==n);
  lua_setallocf(L,other,&h);
  lua_close(U);
  assert(h.count>n&&!a.live&&!a.bytes);
  puts("allocator: shared changes, callback identity, default panic and lua_ident OK");
}
