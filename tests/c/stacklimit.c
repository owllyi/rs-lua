/* A full Lua stack is a runtime error. The host allocator can fail even
 * while the VM attempts to make the emergency message space available. */
#include "alloc.h"
#include "lauxlib.h"
#include "lualib.h"
#include <limits.h>
#include <stdio.h>

static const char recursive[] =
  "local function f()\n"
  " local a,b,c,d,e,f1,g,h,i,j,k,l,m,n,o,p,q,r,s,t,u,v,w,x,y,z\n"
  " f()\n"
  "end\n"
  "f()";
static const char varargs[] =
  "local function f(...t)\n t.n=1000000\n return ... end\nreturn f()";
static int handled;

static void load(lua_State *L, const char *src) {
  assert(luaL_loadbufferx(L,src,strlen(src),"=limit","t") == LUA_OK);
}

static int message(lua_State *L) {
  assert(lua_gettop(L) == 1 && strstr(lua_tostring(L,1),"stack overflow"));
  assert(lua_checkstack(L, 80));
  lua_Debug frame;
  assert(lua_getstack(L,1,&frame));
  assert(lua_getinfo(L,"lS",&frame) && frame.currentline == 3);
  for (int i = 0; i < 80; i++) lua_pushinteger(L,i);
  lua_gc(L,LUA_GCCOLLECT);
  lua_settop(L, 1);
  ++handled;
  lua_pushliteral(L,"caught");
  return 1;
}

static void recover(lua_State *L) {
  lua_settop(L, 0);
  load(L,"return 21*2");
  assert(lua_pcall(L,0,1,0) == LUA_OK && lua_tointeger(L,1) == 42);
  lua_pop(L, 1);
}

static void recurse(lua_State *L) {
  lua_pushcfunction(L,message);
  load(L,recursive);
  assert(lua_pcall(L,0,LUA_MULTRET,1) == LUA_ERRRUN && handled == 1);
  assert(lua_gettop(L) == 2 && !strcmp(lua_tostring(L,-1),"caught"));
  recover(L);
  load(L,recursive);  /* another overflow while handling the first one */
  load(L,recursive);
  assert(lua_pcall(L,0,LUA_MULTRET,1) == LUA_ERRERR);
  assert(!strcmp(lua_tostring(L,-1),"error in error handling"));
  recover(L);
  load(L,recursive);
  assert(lua_pcall(L,0,LUA_MULTRET,0) == LUA_ERRRUN);
  assert(strstr(lua_tostring(L,-1),"stack overflow"));
  recover(L);
}

static void emergency(lua_State *L) {
  int top = lua_gettop(L);
  assert(!lua_checkstack(L,INT_MAX));
  assert(lua_gettop(L) == top);
  assert(lua_checkstack(L,1000000));
  assert(lua_checkstack(L,1000198));
  assert(!lua_checkstack(L,1000199));
  assert(!lua_checkstack(L,1000200));
}

typedef struct { Ledger ledger; int fail_large, denied; } Host;

static void *allocate(void *ud, void *p, size_t old, size_t size) {
  Host *h = ud;
  /* Permit the closure and vararg table, but reject the emergency stack. */
  if (h->fail_large && size > old && size >= 1000000) {
    h->denied++;
    return NULL;
  }
  return tracked_alloc(&h->ledger, p, old, size);
}

static void allocation_failure(void) {
  Host host={0};
  lua_State *L=lua_newstate(allocate,&host,97);
  assert(L);
  load(L,varargs);
  lua_pushvalue(L,1);
  host.fail_large=1;
  int rc=lua_pcall(L,0,1,0);
  host.fail_large=0;
  assert(host.denied > 0);
  assert(rc==LUA_ERRMEM && !strcmp(lua_tostring(L,-1),"not enough memory"));
  lua_pop(L,1);
  assert(lua_pcall(L,0,1,0)==LUA_ERRRUN);
  assert(strstr(lua_tostring(L,-1),"stack overflow"));
  recover(L);
  lua_close(L);
  assert(!host.ledger.bytes && !host.ledger.live);
}

/* A broken inherited depth check must still terminate this regression.
 * Each mode stops at 225 even if the native guard is never reached. */
static void native_depth(lua_State *L) {
  luaL_openselectedlibs(L, LUA_GLIBK | LUA_COLIBK | LUA_STRLIBK, 0);
  load(L,
    "local c=coroutine\n"
    "for mode=1,3 do\n"
    " local n=0\n"
    " local function visit()\n"
    "  n=n+1; if n>=225 then return true end\n"
    "  if mode==1 then return c.wrap(visit)() end\n"
    "  local ok,msg=pcall(mode==2 and c.wrap(visit) or visit)\n"
    "  if not ok then error(msg,0) end\n"
    " end\n"
    " local ok,msg=pcall(visit)\n"
    " assert(not ok and msg:find('C stack overflow',1,true))\n"
    " assert(n==(mode==2 and 99 or 198))\n"
    "end\n"
    "local function handle(n)\n"
    " if type(n)~='number' then return n end\n"
    " if n==0 then return 'done' end; error(n-1)\n"
    "end\n"
    "local ok,msg=xpcall(error,handle,170);assert(not ok and msg=='done')\n"
    "ok,msg=xpcall(error,handle,300);assert(not ok and msg=='C stack overflow')\n"
    "local calls=0;ok,msg=xpcall(error,function(e)\n"
    " calls=calls+1; if calls<225 then error(e,0) end\n"
    "end,7);assert(not ok and calls==216 and msg=='error in error handling')\n"
    "local times=0; local thread\n"
    "for i=1,225 do\n"
    " local older=thread\n"
    " thread=c.create(function()\n"
    "  local item <close> = setmetatable({},{__close=function()\n"
    "   times=times+1; if older then assert(c.close(older)) end\n"
    "  end})\n"
    "  c.yield()\n"
    " end);assert(c.resume(thread))\n"
    "end\n"
    "local ok,msg=c.close(thread)\n"
    "assert(not ok and msg:find('C stack overflow',1,true) and times==198)\n"
    "assert(c.wrap(function() return 42 end)()==42)");
  assert(lua_pcall(L,0,0,0)==LUA_OK && lua_gettop(L)==0);
}

/* Capacity granted to an active C function survives a nested protected
 * failure and a collection, but must not become visible as hook arguments. */
static int nested_failure(lua_State *L) {
  assert(lua_checkstack(L, 65536));
  lua_pushliteral(L, "nested failure");
  return lua_error(L);
}

static void use_grant(lua_State *L, int n) {
  assert(lua_gettop(L) == 0);
  lua_gc(L, LUA_GCCOLLECT);
  for (int i = 1; i <= n; i++) lua_pushinteger(L, i);
  assert(lua_gettop(L) == n && lua_tointeger(L, -1) == n);
  lua_settop(L, 0);
}

static int outer_call(lua_State *L) {
  assert(lua_checkstack(L, 8192));
  lua_pushcfunction(L, nested_failure);
  assert(lua_pcall(L, 0, 0, 0) == LUA_ERRRUN);
  assert(!strcmp(lua_tostring(L, -1), "nested failure"));
  lua_pop(L, 1);
  use_grant(L, 8192);
  lua_pushinteger(L, 71);
  return 1;
}

static int returns;
static void return_hook(lua_State *L, lua_Debug *ar) {
  assert(ar->event == LUA_HOOKRET);
  assert(lua_gettop(L) == 1 && lua_tointeger(L, -1) == 71);
  ++returns;
}

static void nested_grants(lua_State *L) {
  assert(lua_checkstack(L, 2048));
  lua_sethook(L, return_hook, LUA_MASKRET, 0);
  lua_pushcfunction(L, outer_call);
  assert(lua_pcall(L, 0, 1, 0) == LUA_OK);
  lua_sethook(L, NULL, 0, 0);
  assert(returns == 1 && lua_tointeger(L, -1) == 71);
  lua_pop(L, 1);
  use_grant(L, 2048);
}

int main(void) {
  lua_State *L=luaL_newstate();
  assert(L);
  nested_grants(L);
  recurse(L);
  emergency(L);
  native_depth(L);
  lua_close(L);
  allocation_failure();
  puts("stack: runtime overflow, emergency space, handler failure, OOM and recovery OK");
}
