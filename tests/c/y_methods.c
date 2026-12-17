#include "alloc.h"
#include "lauxlib.h"
#include "lualib.h"
#include <stdio.h>

static int pause_at(lua_State *T) { return lua_yield(T, 1); }
static int blocked_index(lua_State *T) {
  lua_getfield(T, 1, "unknown"); return 1;
}

static void one(lua_State *L, const char *source, int yields, int expected) {
  lua_State *T=lua_newthread(L);
  assert(luaL_loadstring(T,source)==LUA_OK);
  int n=-1;
  for(int i=1;i<=yields;i++){
    int rc=lua_resume(T,L,i==1 ? 0 : 1,&n);
    if(rc!=LUA_YIELD)fprintf(stderr,"expected yield %d status %d: %s\n",i,rc,source);
    assert(rc==LUA_YIELD && n==1 && lua_tointeger(T,-1)==i);
    lua_pop(T,1);
    assert(lua_checkstack(T,4096));
    lua_gc(L,LUA_GCCOLLECT);
    lua_pushinteger(T,10+i);
  }
  int rc=lua_resume(T,L,yields ? 1:0,&n);
  if(rc!=LUA_OK || n!=1 || lua_tointeger(T,1)!=expected)
    fprintf(stderr,"bad result %d/%d expected %d in %s\n",rc,n,expected,source);
  assert(rc==LUA_OK && n==1 && lua_tointeger(T,1)==expected);
  lua_pop(L,1);
}
int main(void) {
  Ledger a={0};lua_State *L=lua_newstate(tracked_alloc,&a,2026);assert(L);
  lua_pushcfunction(L,luaopen_base);lua_call(L,0,0);
  lua_register(L,"pause",pause_at);
  lua_register(L,"blocked_index",blocked_index);
  one(L,"local i=0;local function m() i=i+1;return pause(i) end;"
        "local x=setmetatable({},{__index=m,__newindex=m,__add=m,__unm=m,__len=m,__bnot=m});"
        "local a=x.name; x.field=8; local b=x[5];local c=x+3; local d=-x;"
        "local e=#x;local f=~x; return a+b+c+d+e+f+i",7,93);
  one(L,"local i=0;local function m() i=i+1;return pause(i)~=12 end;"
        "local mt={__lt=m,__le=m,__eq=m};local a,b=setmetatable({},mt),setmetatable({},mt);"
        "local x=0;if a<b then x=x+1 end;if a<=b then x=x+2 end;if a==b then x=x+4 end;"
        "return x+i",3,8);
  one(L,"local i=0;local x=setmetatable({},{__concat=function(a,b)i=i+1;return pause(i) end});"
        "local y=x..x..x..x;return y+i",3,16);
  one(L,"local x=setmetatable({a=8},{__index=function(o,k)local n=pause(1);"
        "return function(y,v) return y.a+v+n end end});return x:test(23)",1,42);
  one(L,"local x=setmetatable({},{__index=function()return pause(1) end});"
        "local ok,msg=pcall(blocked_index,x); if ok then return 0 end;return 1",0,1);
  one(L,"local function it(_,v) if v==nil then return pause(1) end end;"
        "local n=0;for x in it do n=n+x end;return n",1,11);
  one(L,"local f=setmetatable({},{__call=pause});return f(1)",1,11);
  lua_close(L);assert(!a.live&&!a.bytes);
  puts("yielding arithmetic, comparisons, indexing, concat, calls, iterators and blocked C API OK");
}
