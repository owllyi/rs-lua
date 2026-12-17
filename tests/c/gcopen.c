/* Open upvalues retain captured cells, not the entire coroutine. */
#include "lua.h"
#include "lauxlib.h"
#include "lualib.h"
#include <assert.h>
#include <stdio.h>

static const char check[] =
"local gc=collectgarbage; local c=coroutine; local close_count=0\n"
"gc('stop'); gc('param','minormajor',0)\n"
"local w=setmetatable({}, {__mode='v'})\n"
"local function create(mode)\n"
"  local co=c.create(function()\n"
"    local guard <close> = setmetatable({},{__close=function() close_count=close_count+1 end})\n"
"    local x={value=37};local y='inside';local extra={}\n"
"    w[2]=extra\n"
"    local function read() return x.value,y end\n"
"    local function write(v) x={value=v}; y='after' end\n"
"    local unused=function() return extra end\n"
"    c.yield(read,write);return read()\n"
"  end)\n"
"  w[1]=co;local ok,r,b=c.resume(co);assert(ok)\n"
"  if mode==1 then return r,b,co end\n"
"  if mode==2 then setmetatable({co},{__gc=function(o) saved=o[1] end}) end\n"
"  return r,b\n"
"end\n"
"for _,kind in ipairs{'incremental','generational'} do\n"
"  gc(kind);gc()\n"
"  for mode=0,2 do\n"
"    local closed=close_count;local read,write,live=create(mode)\n"
"    assert(debug.upvalueid(read,1)==debug.upvalueid(write,1))\n"
"    local id=debug.upvalueid(read,1)\n"
"    if kind=='generational' then gc('step',0) else gc() end\n"
"    gc();gc();assert(read()==37 and close_count==closed)\n"
"    if mode==0 then assert(w[1]==nil and w[2]==nil,'coroutine kept alive by captures') end\n"
"    if mode==1 then assert(w[1]==live and w[2]) end\n"
"    if mode==2 then assert(saved and c.status(saved)=='suspended');live=saved;saved=nil end\n"
"    write(91);gc();local x,y=read();assert(x==91 and y=='after')\n"
"    assert(debug.upvalueid(read,1)==id and debug.upvalueid(write,1)==id)\n"
"    if live then local ok,a,b=c.resume(live);assert(ok and a==91 and b=='after');"
"       assert(close_count==closed+1) end\n"
"  end\n"
"end\n";

int main(void) {
    lua_State *L=luaL_newstate();
    assert(L);
    luaL_openselectedlibs(L,LUA_GLIBK|LUA_COLIBK|LUA_DBLIBK,0);
    int rc=luaL_loadbufferx(L,check,sizeof(check)-1,"=gc-open","t");
    if (!rc) rc=lua_pcall(L,0,0,0);
    if (rc) fprintf(stderr,"%s\n",lua_tostring(L,-1));
    lua_close(L);
    if (rc) return 1;
    puts("GC: capture identity, dead owner, live owner, resurrection and close count OK");
}
