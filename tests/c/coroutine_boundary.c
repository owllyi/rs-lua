/* A manually invoked library pointer must unwind its caller. Rebinding
 * the same pointer as a Lua function must preserve identity and results. */
#include <assert.h>
#include <stdio.h>
#include "lauxlib.h"
#include "lualib.h"

static lua_CFunction detached;
static int continued;

static int indirect(lua_State *L) {
  int n = detached(L);
  continued++;
  return n;
}

int main(void) {
  lua_State *L = luaL_newstate();
  assert(L);
  luaL_openlibs(L);
  lua_getglobal(L, "coroutine");
  lua_getfield(L, -1, "yield");
  detached = lua_tocfunction(L, -1);
  assert(detached);
  lua_pushcfunction(L, detached);
  assert(lua_rawequal(L, -1, -2));
  assert(lua_topointer(L, -1) == lua_topointer(L, -2));
  lua_setglobal(L, "rebound");
  lua_pop(L, 2);
  lua_pushcfunction(L, indirect);
  lua_setglobal(L, "indirect");
  int rc = luaL_dostring(L,
    "local y=coroutine.yield; local t={[y]=1}; assert(t[rebound]==1) "
    "t[rebound]=2; assert(t[y]==2) "
    "for _,f in ipairs{y,rebound,indirect} do "
    " assert(not pcall(f,1)) "
    " local co=coroutine.create(function() "
    "  local a,b=f(false,nil,7); assert(a==42 and b==false) "
    "  collectgarbage(); return f('again') end) "
    " local ok,x,z,n=coroutine.resume(co); assert(ok and x==false and z==nil and n==7) "
    " ok,x=coroutine.resume(co,42,false); assert(ok and x=='again') "
    " ok,x=coroutine.resume(co,99); assert(ok and x==99 and coroutine.status(co)=='dead') "
    "end");
  if (rc) fprintf(stderr, "%s\n", lua_tostring(L, -1));
  assert(rc == LUA_OK && continued == 0);
  lua_close(L);
  return 0;
}
