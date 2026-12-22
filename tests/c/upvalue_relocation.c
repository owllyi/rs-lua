// Force realloc to move, then fail stack growth with two live captures.
#include "lua.h"
#include "lauxlib.h"
#include <assert.h>
#include <stdlib.h>
#include <string.h>

typedef struct { int block; int rejected; } Policy;

static void *moving(void *ud, void *old, size_t osize, size_t nsize) {
  Policy *p = ud;
  if (!nsize) {
    free(old);
    return NULL;
  }
  if (p->block && nsize > 65536 && (!old || nsize > osize)) {
    p->rejected++;
    return NULL;
  }
  void *next = malloc(nsize);
  if (!next) return NULL;
  if (old) {
    memcpy(next, old, osize < nsize ? osize : nsize);
    free(old);
  }
  return next;
}

static int resize(lua_State *L) {
  void *ud;
  lua_getallocf(L, &ud);
  Policy *p = ud;
  if (lua_toboolean(L, 1)) {
    assert(lua_checkstack(L, 20000));
    return 0;
  }
  p->block = 1;
  int ok = lua_checkstack(L, 20000);
  p->block = 0;
  assert(!ok && p->rejected > 0);
  return 0;
}

int main(void) {
  Policy policy = {0};
  lua_State *L = lua_newstate(moving, &policy, 17);
  assert(L);
  lua_pushcfunction(L, resize);
  lua_setglobal(L, "resize");
  int status = luaL_dostring(L,
    "local x,y=4,5; local function f() x=x+1; y=y+2; return x+y end "
    "resize(false); local n=f(); resize(true); return n,f(),f");
  assert(status == LUA_OK && lua_tointeger(L, -3) == 12 && lua_tointeger(L, -2) == 15);
  lua_call(L, 0, 1);
  assert(lua_tointeger(L, -1) == 18);
  lua_close(L);
  return 0;
}
