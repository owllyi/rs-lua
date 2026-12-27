// Compile without NDEBUG. Run single threaded against Lua 5.5.1 or rs-lua full.
#include "lua.h"
#include "lauxlib.h"
#include "lualib.h"
#include <assert.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
static int mode, watching, moves, calls;
static void *alloc(void *u, void *p, size_t old, size_t n) {
    (void)u;
    if (!n) { free(p); return NULL; }
    if (!watching || mode != 3 || !p || n <= old) return realloc(p,n);
    void *q = malloc(n);
    if (!q) return NULL;
    memcpy(q,p,old);
    free(p);
    ++moves;
    return q;
}
static int visit(lua_State *L) {
    int d = (int)luaL_checkinteger(L,1);
    int slot = lua_absindex(L,-1);
    assert(slot == 2 && lua_isfunction(L,slot));
    ++calls;
    int before = moves;
    watching = 1;
    int ok = !mode || mode==4 || lua_checkstack(L, 512 << (6-d));
    watching = 0;
    assert(ok && (mode != 3 || moves > before));
    assert(lua_gettop(L)==2 && lua_tointeger(L,1)==d);
    lua_pushvalue(L,slot);
    lua_pushinteger(L,d);
    if (lua_pcall(L,1,1,0)!=LUA_OK) return lua_error(L);
    assert(lua_gettop(L)==3 && lua_tointeger(L,1)==d && lua_isfunction(L,slot));
    return 1;
}
int main(void) {
    for(mode=0;mode<5;++mode) {
        double elapsed=0;
        calls=moves=0;
        for(int i=0;i<100;++i) {
            lua_State *L=lua_newstate(alloc,NULL,23);
            assert(L);
            luaL_openlibs(L);
            lua_pushcfunction(L,visit);
            lua_setglobal(L,"visit");
            if(mode==1 || mode==4) assert(lua_checkstack(L,65536));
            assert(luaL_loadstring(L,
              "local function run(d,fail) local x=10+d "
              "local function f(k) assert(k==d) x=x+1 "
              "if d==0 then if fail then error('leaf') end return x end "
              "return x+run(d-1,fail) end "
              "local y=visit(d,f) assert(x==11+d) return y end "
              "assert(run(6,false)==98) return run")==LUA_OK);
            if (getenv("V9_PAUSE_GC")) lua_gc(L,LUA_GCSTOP);
            clock_t start=clock();
            assert(lua_pcall(L,0,1,0)==LUA_OK);
            elapsed+=(double)(clock()-start)/CLOCKS_PER_SEC;
            if (getenv("V9_PAUSE_GC")) lua_gc(L,LUA_GCRESTART);
            int saved=mode;
            mode=1;
            assert(!lua_checkstack(L,2000000) && lua_gettop(L)==1);
            lua_pushvalue(L,1); lua_pushinteger(L,6); lua_pushboolean(L,1);
            assert(lua_pcall(L,2,1,0)==LUA_ERRRUN);
            assert(strstr(lua_tostring(L,-1),"leaf"));
            lua_pop(L,1);
            lua_gc(L,LUA_GCCOLLECT);
            lua_pushinteger(L,6); lua_pushboolean(L,0);
            assert(lua_pcall(L,2,1,0)==LUA_OK && lua_tointeger(L,-1)==98);
            mode=saved;
            lua_close(L);
        }
        assert(calls==2100);
        printf("mode=%d calls=%d moves=%d us=%.2f\n",mode,calls,moves,elapsed*1e4);
    }
}
