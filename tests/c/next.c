#include "alloc.h"
#include <stdio.h>

static int advance(lua_State *L) {
  return lua_next(L,1) ? 2 : 0;
}

static void record(lua_State *L, int id) {
  lua_pushinteger(L,id);
  lua_rawset(L,1);
}

static int fill(lua_State *L) {
  int n=0;
  for (int i=1;i<=96;i++) {
    lua_pushinteger(L,i); record(L,++n);
    lua_pushinteger(L,-i); record(L,++n);
    lua_pushnumber(L,i+0.25); record(L,++n);
    char key[80];
    snprintf(key,sizeof(key),"short.%d",i);
    lua_pushstring(L,key); record(L,++n);
    snprintf(key,sizeof(key),"long.string.key.to.exercise.deleted.object.identity.%d",i);
    lua_pushstring(L,key); record(L,++n);
  }
  lua_pushinteger(L,LUA_MAXINTEGER); record(L,++n);
  lua_pushinteger(L,LUA_MININTEGER); record(L,++n);
  lua_pushboolean(L,0); record(L,++n);
  lua_pushboolean(L,1); record(L,++n);
  lua_pushthread(L); record(L,++n);
  lua_pushlightuserdata(L,L); record(L,++n);
  lua_pushcfunction(L,advance); record(L,++n);
  lua_pushinteger(L,3); lua_pushcclosure(L,advance,1); record(L,++n);
  lua_newtable(L); record(L,++n);
  return n;
}

static void visit(lua_State *L, int expected, int remove) {
  unsigned char seen[512]={0};
  int count=0;
  assert(lua_gettop(L)==1);
  lua_pushnil(L);
  while (lua_next(L,-2)) {
    assert(lua_gettop(L)==3 && lua_isinteger(L,3));
    lua_Integer id=lua_tointeger(L,3);
    assert(id>0 && id<=expected && !seen[id]);
    seen[id]=1;
    ++count;
    lua_pushvalue(L,2); lua_rawget(L,1);
    assert(lua_rawequal(L,3,4));
    lua_pop(L,2);
    if (remove) {
      lua_pushvalue(L,2); lua_pushnil(L); lua_rawset(L,1);
      lua_gc(L,LUA_GCCOLLECT);
    }
  }
  assert(count==expected && lua_gettop(L)==1);
}

/* Lua compares deleted long strings by bytes until its next traversal of
 * the table. Once it clears the key, only the original address can resume. */
static int cursor(lua_State *L, int k) {
  lua_pushcfunction(L, advance);
  lua_pushvalue(L, 1);
  lua_pushvalue(L, k);
  int status = lua_pcall(L, 2, 0, 0);
  if (status != LUA_OK) {
    assert(status == LUA_ERRRUN && strstr(lua_tostring(L, -1), "invalid key"));
    lua_pop(L, 1);
  }
  return status == LUA_OK;
}

static void deleted_string(lua_State *L, size_t n, int ext, int gc) {
  static char bytes[4097], copy[4097];
  memset(bytes, 'x', n);
  bytes[n] = 0;
  bytes[n / 2] = 0;
  memcpy(copy, bytes, n + 1);
  lua_gc(L, LUA_GCSTOP);
  lua_newtable(L);
  const char *orig = ext & 1 ? lua_pushexternalstring(L, bytes, n, NULL, NULL)
                             : lua_pushlstring(L, bytes, n);
  const char *other = ext & 2 ? lua_pushexternalstring(L, copy, n, NULL, NULL)
                              : lua_pushlstring(L, bytes, n);
  lua_pushvalue(L, 2);
  lua_pushboolean(L, 1);
  lua_rawset(L, 1);
  lua_pushnil(L);
  assert(lua_next(L, 1));
  const char *key = lua_tostring(L, -2);
  assert(key == orig || (n <= 40 && (ext & 1)));
  lua_pop(L, 2);
  lua_pushvalue(L, 2);
  lua_pushnil(L);
  lua_rawset(L, 1);
  if (gc) lua_gc(L, LUA_GCCOLLECT);
  assert(cursor(L, 2) == (!gc || n > 40 || !(ext & 1)));
  assert(cursor(L, 3) == (!gc || (n <= 40 && !(ext & 2))));
  lua_pushvalue(L, 3);
  lua_pushboolean(L, 1);
  lua_rawset(L, 1);
  lua_pushnil(L);
  assert(lua_next(L, 1));
  const char *now = lua_tostring(L, -2);
  if (n > 40) assert(now == (gc ? other : key));
  else assert(now != bytes && now != copy);
  lua_settop(L, 0);
  lua_gc(L, LUA_GCRESTART);
  lua_gc(L, LUA_GCCOLLECT);
}

static void deleted_strings(lua_State *L) {
  const size_t sizes[] = {1, 39, 40, 41, 200, 4096};
  for (int mode = 0; mode < 2; ++mode) {
    lua_gc(L, mode ? LUA_GCGEN : LUA_GCINC, 0, 0, 0);
    for (size_t i = 0; i < sizeof sizes / sizeof sizes[0]; ++i)
      for (int ext = 0; ext < 4; ++ext)
        for (int gc = 0; gc < 2; ++gc)
          deleted_string(L, sizes[i], ext, gc);
  }
}

int main(void) {
  Ledger mem={0};
  lua_State *L=lua_newstate(tracked_alloc,&mem,888);
  assert(L);
  lua_newtable(L);
  visit(L,0,0);
  int n=fill(L);
  visit(L,n,0);
  lua_pushcfunction(L,advance); lua_pushvalue(L,1); lua_pushliteral(L,"absent");
  assert(lua_pcall(L,2,0,0)==LUA_ERRRUN);
  assert(strstr(lua_tostring(L,-1),"invalid key to 'next'"));
  lua_pop(L,1);
  visit(L,n,1);
  visit(L,0,0);
  assert(fill(L)==n);
  visit(L,n,0);
  lua_settop(L,0);
  deleted_strings(L);
  lua_close(L);
  assert(!mem.bytes && !mem.live);
  printf("next: %d mixed keys, deletion during GC, invalid key, reuse, 96 string cursors OK\n",n);
}
