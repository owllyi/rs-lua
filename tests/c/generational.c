/* Keep each supported kind of old owner alive across young collections.
 * An unreachable old external string must live until a major/full cycle. */
#include "alloc.h"
#include "lauxlib.h"
#include "lualib.h"
#include <stdio.h>

static void *drop(void *ud, void *p, size_t old, size_t size) {
    (void)p; (void)old;
    assert(size == 0);
    ++*(int*)ud;
    return NULL;
}
static void token(lua_State *L, int *counter) {
    static const char text[] = "fresh reference through an old owner";
    lua_pushexternalstring(L,text,sizeof(text)-1,drop,counter);
}
static int captured(lua_State *L) {
    lua_pushvalue(L,lua_upvalueindex(1));
    return 1;
}
static void minor(lua_State *L) {
    for (int i=0;i<4;i++) {
        assert(!lua_gc(L,LUA_GCSTEP,(size_t)0));
        assert(!lua_gc(L,LUA_GCISRUNNING));
    }
}
static void edges(void) {
    Ledger mem={0};
    lua_State *L=lua_newstate(tracked_alloc,&mem,271);
    int old=0, dead=0, refs=0;
    assert(L);
    lua_gc(L,LUA_GCSTOP);
    lua_gc(L,LUA_GCPARAM,LUA_GCPMINORMAJOR,0);
    lua_createtable(L,4,4);                              /* 1 */
    lua_pushinteger(L,3); lua_setfield(L,1,"key");
    lua_pushinteger(L,3); lua_rawseti(L,1,1);
    lua_newuserdatauv(L,16,1);                          /* 2 */
    lua_pushnil(L); lua_pushcclosure(L,captured,1);     /* 3 */
    lua_State *T=lua_newthread(L);                      /* 4 */
    token(L,&old);
    assert(lua_gc(L,LUA_GCGEN)==LUA_GCINC);
    lua_pop(L,1);
    token(L,&dead); lua_pop(L,1);
    token(L,&refs); lua_rawseti(L,1,1);
    token(L,&refs); lua_setfield(L,1,"key");
    token(L,&refs); assert(lua_setiuservalue(L,2,1));
    token(L,&refs); assert(lua_setupvalue(L,3,1));
    token(T,&refs);
    lua_newtable(L);
    token(L,&refs); lua_rawseti(L,-2,1);
    lua_setmetatable(L,2);
    minor(L);
    assert(!refs && !old && dead==1);
    assert(lua_rawgeti(L,1,1)==LUA_TSTRING);
    lua_getfield(L,1,"key");assert(lua_rawequal(L,-1,-2));
    lua_getiuservalue(L,2,1);assert(lua_rawequal(L,-1,-2));
    lua_pushvalue(L,3);assert(lua_pcall(L,0,1,0)==LUA_OK);
    assert(lua_rawequal(L,-1,-2));
    lua_xmove(T,L,1);assert(lua_rawequal(L,-1,-2));
    assert(lua_getmetatable(L,2));lua_rawgeti(L,-1,1);
    assert(lua_rawequal(L,-1,-3));
    lua_settop(L,0);
    minor(L);
    assert(!refs && !old && dead==1);
    lua_gc(L,LUA_GCCOLLECT);
    assert(refs==6 && old==1 && dead==1);
    lua_close(L);
    assert(!mem.live && !mem.bytes);
}
static void graph(void) {
    lua_State *L=luaL_newstate();
    assert(L);
    luaL_openselectedlibs(L,LUA_GLIBK | LUA_DBLIBK | LUA_COLIBK,0);
    const char *src=
        "local gc=collectgarbage; gc('stop'); gc('param','minormajor',0);"
        "local function make(x) return function()return x end, function(v)x=v end end;"
        "local r,w=make(false);local alias=make(false);local weak=setmetatable({},{__mode='kv'});"
        "local t,slots={x=false},{false}; gc('generational');"
        "local function step(n) for i=1,n do gc('step',0) end end;"
        "local function put(n) w({n});t.x={n};slots[1]={n};weak[{}]={n} end;"
        "put(31);step(1);put(32);step(3);"
        "assert(r()[1]==32 and t.x[1]==32 and slots[1][1]==32 and next(weak)==nil);"
        "do local child=make({73}); debug.upvaluejoin(alias,1,child,1) end;"
        "step(4);assert(alias()[1]==73);"
        "local parent={};t.x=parent;step(1);parent.k={22};parent=nil;"
        "step(3);assert(t.x.k[1]==22);"
        "local mt={__index={x={65}}};setmetatable(t.x,mt);mt=nil;"
        "step(4);assert(t.x.x[1]==65);"
        "gc('param','minormajor',1);gc('param','minormul',1);gc('restart');"
        "for i=1,5000 do put(i);if i%25==0 then gc('step',0) end;"
        " if i%503==0 then gc('incremental');gc('generational') end;"
        " assert(r()[1]==i and t.x[1]==i and slots[1][1]==i) end;"
        "gc();gc();assert(next(weak)==nil and alias()[1]==73)";
    int status=luaL_dostring(L,src);
    if(status) fprintf(stderr,"%s\n",lua_tostring(L,-1));
    assert(status==LUA_OK);
    lua_close(L);
}
int main(void) {
    edges();
    graph();
    puts("generational: old vs young, table, userdata, thread, closure, metatable and promotion OK");
}
