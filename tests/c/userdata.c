#include "alloc.h"
#include "lauxlib.h"
#include <stdint.h>
#include <stdio.h>
#define NAME "host.cell"

static int make(lua_State *L) {
  lua_newuserdatauv(L,37,3);
  return 1;
}
static int check(lua_State *L) {
  void *p=luaL_checkudata(L,1,NAME);
  assert(p==lua_touserdata(L,1));
  return 0;
}
static int same(lua_State *L) {
  assert(lua_isuserdata(L,1)&&lua_isuserdata(L,2));
  lua_pushboolean(L,1);
  return 1;
}
static int length(lua_State *L) {
  assert(lua_rawlen(L,1)==37);
  lua_pushinteger(L,12);
  return 1;
}
static int finalized(lua_State *L) {
  int *count = lua_touserdata(L, lua_upvalueindex(1));
  ++*count;
  return 0;
}

static void check_storage(lua_State *L, Ledger *ledger) {
  static const int slots[] = {0, 1, 2, 3, 4, 7, 255, 1024, 32766};
  static const size_t bytes[] = {0, 1, 15, 16, 17, 37, 1024, 1U << 19};
  const size_t alignment = _Alignof(union { LUAI_MAXALIGN; });
  lua_gc(L, LUA_GCSTOP);
  for (size_t i = 0; i < sizeof slots / sizeof *slots; ++i) {
    for (size_t j = 0; j < sizeof bytes / sizeof *bytes; ++j) {
      int drops = 0, n = slots[i];
      size_t size = bytes[j], before = ledger->bytes;
      unsigned char *p = lua_newuserdatauv(L, size, n);
      assert(p && (uintptr_t)p % alignment == 0);
      /* Lua 5.5.1, default Linux x86-64 SDK. Verify the actual request. */
      if (sizeof(void *) == 8 && alignment == 16)
        assert(ledger->bytes - before == size + (n ? 48 : 32) + 16u * n);
      if (size) memset(p, 0x5a, size);
      lua_newtable(L);
      lua_pushlightuserdata(L, &drops);
      lua_pushcclosure(L, finalized, 1);
      lua_setfield(L, -2, "__gc");
      assert(lua_setmetatable(L, 1));
      for (int k = 1; k <= n; ++k) {
        assert(lua_getiuservalue(L, 1, k) == LUA_TNIL);
        lua_pop(L, 1);
        lua_pushinteger(L, k);
        assert(lua_setiuservalue(L, 1, k));
      }
      lua_pushboolean(L, 1);
      assert(!lua_setiuservalue(L, 1, n + 1) && lua_gettop(L) == 1);
      lua_gc(L, LUA_GCCOLLECT);
      assert(!drops && lua_touserdata(L, 1) == p && lua_rawlen(L, 1) == size);
      for (size_t k = 0; k < size; ++k) assert(p[k] == 0x5a);
      for (int k = 1; k <= n; ++k) {
        assert(lua_getiuservalue(L, 1, k) == LUA_TNUMBER && lua_tointeger(L, -1) == k);
        lua_pop(L, 1);
      }
      lua_pop(L, 1);
      lua_gc(L, LUA_GCCOLLECT);
      assert(drops == 1);
      lua_gc(L, LUA_GCCOLLECT);
      assert(drops == 1);
    }
  }
  lua_gc(L, LUA_GCRESTART);
}

static void check_users(lua_State *L) {
  unsigned char *p=lua_newuserdatauv(L,37,3);
  assert(p && (uintptr_t)p%_Alignof(union { LUAI_MAXALIGN; })==0);
  for(int i=0;i<37;i++)p[i]=(unsigned char)(i+10);
  assert(lua_topointer(L,1)==p && lua_rawlen(L,1)==37);
  assert(lua_type(L,1)==LUA_TUSERDATA && lua_isuserdata(L,1));
  for(int i=-1;i<=4;i++) {
    int expected=i>0&&i<=3?LUA_TNIL:LUA_TNONE;
    assert(lua_getiuservalue(L,-1,i)==expected&&lua_isnil(L,-1));lua_pop(L,1);
  }
  lua_pushinteger(L,4);assert(!lua_setiuservalue(L,-2,4)&&lua_gettop(L)==1);
  assert(luaL_testudata(L,1,NAME)==NULL);
  assert(luaL_newmetatable(L,NAME));
  lua_pushcfunction(L,same);lua_setfield(L,2,"__eq");
  lua_pushcfunction(L,length);lua_setfield(L,2,"__len");
  lua_pop(L,1);luaL_setmetatable(L,NAME);
  assert(luaL_testudata(L,1,NAME)==p && luaL_checkudata(L,1,NAME)==p);
  lua_len(L,1);assert(lua_tointeger(L,-1)==12);lua_pop(L,1);
  lua_newuserdatauv(L,0,0);assert(lua_rawlen(L,2)==0);
  assert(!lua_getmetatable(L,2));luaL_setmetatable(L,NAME);
  assert(lua_compare(L,1,2,LUA_OPEQ)&&!lua_rawequal(L,1,2));
  assert(lua_getiuservalue(L,2,1)==LUA_TNONE);lua_pop(L,2);
  lua_newtable(L);lua_pushvalue(L,1);lua_rawseti(L,2,1);
  assert(lua_setiuservalue(L,-2,1));
  lua_pushstring(L,"abc");assert(lua_setiuservalue(L,1,2));
  lua_State *t=lua_newthread(L);assert(lua_topointer(L,2)==t);
  assert(lua_setiuservalue(L,1,3));
  assert(lua_checkstack(L,9000));
  for(int i=0;i<10;i++) {
    lua_gc(L,LUA_GCCOLLECT);
    assert(lua_touserdata(L,1)==p);
    for(int j=0;j<37;j++)assert(p[j]==(unsigned char)(j+10));
    assert(lua_getiuservalue(L,1,1)==LUA_TTABLE);lua_rawgeti(L,2,1);
    assert(lua_rawequal(L,1,3));lua_pop(L,2);
    assert(lua_getiuservalue(L,1,2)==LUA_TSTRING && lua_rawlen(L,2)==3);lua_pop(L,1);
    assert(lua_getiuservalue(L,1,3)==LUA_TTHREAD&&lua_tothread(L,2)==t);lua_pop(L,1);
    lua_gc(L,LUA_GCSTEP,1);
    lua_pushlstring(L,"abc",3);assert(lua_setiuservalue(L,1,2));
  }
  lua_pushlightuserdata(L,p);assert(lua_isuserdata(L,2)&&lua_topointer(L,2)==p);
  assert(luaL_testudata(L,2,NAME)==NULL);
  lua_pushcfunction(L,check);lua_pushvalue(L,2);
  assert(lua_pcall(L,1,0,0)==LUA_ERRRUN);
  assert(strstr(lua_tostring(L,-1),NAME));lua_pop(L,2);
  lua_pushcfunction(L,check);lua_pushvalue(L,1);assert(lua_pcall(L,1,0,0)==LUA_OK);
  lua_pushnil(L);assert(!lua_topointer(L,-1));lua_pop(L,1);
  lua_settop(L,0);lua_gc(L,LUA_GCCOLLECT);
}
int main(void) {
  Ledger a={0};lua_State *L=lua_newstate(tracked_alloc,&a,55);assert(L);
  check_storage(L, &a);
  check_users(L);
  lua_pushcfunction(L,make);
  a.fail_at=a.allocations+1;assert(lua_pcall(L,0,1,0)==LUA_ERRMEM);
  a.fail_at=0;lua_pop(L,1);
  lua_pushcfunction(L,make);assert(lua_pcall(L,0,1,0)==LUA_OK);
  lua_close(L);assert(!a.live&&!a.bytes);
  puts("userdata: aligned storage, identity, metatables, user values, cycles and OOM OK");
}
