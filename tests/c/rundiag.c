/* Exact Lua 5.5.1 runtime diagnostics, using the same host on both engines. */
#include "lua.h"
#include "lauxlib.h"
#include "lualib.h"
#include <assert.h>
#include <stdio.h>
#include <string.h>

typedef struct { const char *src; int strip; const char *expected; } Case;
static const Case cases[]={
  {"local t=setmetatable({},{__index=string}); t:sub()",0,
   "diag:1: calling 'sub' on bad self (string expected, got table)"},
  {"return ('ok'):sub({})",0,
   "diag:1: bad argument #1 to 'sub' (number expected, got table)"},
  {"return table.sort({1,2,3}, table.sort)",0,
   "bad argument #1 to 'table.sort' (table expected, got number)"},
  {"return string.gsub('s','s',setmetatable)",0,
   "bad argument #1 to 'setmetatable' (table expected, got string)"},
  {"return string.rep('p', 2.5)",0,
   "diag:1: bad argument #2 to 'rep' (number has no integer representation)"},
  {"return table.unpack({}, {})",0,
   "diag:1: bad argument #2 to 'unpack' (number expected, got table)"},
  {"return math.huge << 1",0,
   "diag:1: number (field 'huge') has no integer representation"},
  {"return 2.3 >> 0",0,
   "diag:1: number has no integer representation"},
  {"local x=1.5; return x & 2",0,
   "diag:1: number (local 'x') has no integer representation"},
  {"local x=1.5; return 2 & x",0,
   "diag:1: number (local 'x') has no integer representation"},
  {"local x=1.5; return 2 << x",0,
   "diag:1: number (local 'x') has no integer representation"},
  {"local x=1.5; return x >> 1",0,
   "diag:1: number (local 'x') has no integer representation"},
  {"local x=1.5; return ~x",0,
   "diag:1: number (local 'x') has no integer representation"},
  {"local x=1.5; local y=1.5; return x | y",0,
   "diag:1: number (local 'x') has no integer representation"},
  {"local x=1; local y=1.5; return x | y",0,
   "diag:1: number (local 'y') has no integer representation"},
  {"local t={value=0.5}; return 2 ~ t.value",0,
   "diag:1: number (field 'value') has no integer representation"},
  {"local t={value=0.5}; return t.value << 1",0,
   "diag:1: number (field 'value') has no integer representation"},
  {"local t={0.5}; return 1 & t[1]",0,
   "diag:1: number (field 'integer index') has no integer representation"},
  {"local t={['字段']=0.5}; return t['字段'] << 1",0,
   "diag:1: number (field '字段') has no integer representation"},
  {"local x=0/0; return x & 1",0,
   "diag:1: number (local 'x') has no integer representation"},
  {"local x=1.5;return (function() return x | 1 end)()",0,
   "diag:1: number (upvalue 'x') has no integer representation"},
  {"local x=true; return x + 1",0,
   "diag:1: attempt to perform arithmetic on a boolean value (local 'x')"},
  {"local x=true; return 2.5 * x",0,
   "diag:1: attempt to perform arithmetic on a boolean value (local 'x')"},
  {"local a,b,c; return a-b",0,
   "diag:1: attempt to perform arithmetic on a nil value (local 'a')"},
  {"local x={}; return -x",0,
   "diag:1: attempt to perform arithmetic on a table value (local 'x')"},
  {"local x=true; return ~x",0,
   "diag:1: attempt to perform bitwise operation on a boolean value (local 'x')"},
  {"local a=nil; return 4 & a",0,
   "diag:1: attempt to perform bitwise operation on a nil value (local 'a')"},
  {"return not_defined + 1",0,
   "diag:1: attempt to perform arithmetic on a nil value (global 'not_defined')"},
  {"local t={}; return 2 + t.unknown",0,
   "diag:1: attempt to perform arithmetic on a nil value (field 'unknown')"},
  {"local x=nil;return x[1]",0,
   "diag:1: attempt to index a nil value (local 'x')"},
  {"return no_such_table.name",0,
   "diag:1: attempt to index a nil value (global 'no_such_table')"},
  {"local t={}; return t.missing.x",0,
   "diag:1: attempt to index a nil value (field 'missing')"},
  {"local t={}; local k='abc'; return t[k].name",0,
   "diag:1: attempt to index a nil value (field '?')"},
  {"local t={}; return t[5].missing",0,
   "diag:1: attempt to index a nil value (field 'integer index')"},
  {"local x=false; return (function() return x.name end)()",0,
   "diag:1: attempt to index a boolean value (upvalue 'x')"},
  {"local x=false; return (function() x.y=1 end)()",0,
   "diag:1: attempt to index a boolean value (upvalue 'x')"},
  {"local x=42; x.y=2",0,
   "diag:1: attempt to index a number value (local 'x')"},
  {"local x=42; x[3]=2",0,
   "diag:1: attempt to index a number value (local 'x')"},
  {"local x=42; local k='y'; x[k]=2",0,
   "diag:1: attempt to index a number value (local 'x')"},
  {"local x=false; return x:missing()",0,
   "diag:1: attempt to index a boolean value (local 'x')"},
  {"local t={};return t:missing()",0,
   "diag:1: attempt to call a nil value (method 'missing')"},
  {"local t={};return t.missing()",0,
   "diag:1: attempt to call a nil value (field 'missing')"},
  {"return no_such_function()",0,
   "diag:1: attempt to call a nil value (global 'no_such_function')"},
  {"local x=false; x()",0,
   "diag:1: attempt to call a boolean value (local 'x')"},
  {"local x=2; return #x",0,
   "diag:1: attempt to get length of a number value (local 'x')"},
  {"local t={};return #t.item",0,
   "diag:1: attempt to get length of a nil value (field 'item')"},
  {"local x=false;return 'abc'..x",0,
   "diag:1: attempt to concatenate a boolean value (local 'x')"},
  {"local x=false;return x..'abc'",0,
   "diag:1: attempt to concatenate a boolean value (local 'x')"},
  {"local x=false;return 'abc'..x..'def'",0,
   "diag:1: attempt to concatenate a boolean value (local 'x')"},
  {"local t=setmetatable({},{__index=42});return t.x",0,
   "diag:1: attempt to index a number value"},
  {"local t=setmetatable({},{__newindex=42});t.x=1",0,
   "diag:1: attempt to index a number value"},
  {"local t=setmetatable({},{__name='Matrix'});return t+1",0,
   "diag:1: attempt to perform arithmetic on a Matrix value (local 't')"},
  {"local t=setmetatable({},{__name='Matrix'});return t()",0,
   "diag:1: attempt to call a Matrix value (local 't')"},
  {"local t=setmetatable({},{__name='Matrix'});return t<{}",0,
   "diag:1: attempt to compare Matrix with table"},
  {"local t=setmetatable({},{__name='Matrix'});return t<t",0,
   "diag:1: attempt to compare two Matrix values"},
  {"local t=setmetatable({},{__name='Matrix'});for i=1,t do end",0,
   "diag:1: bad 'for' limit (number expected, got Matrix)"},
  {"local t=setmetatable({},{__name='A\\255B\\0C'});return t+1",0,
   "diag:1: attempt to perform arithmetic on a A\377B value (local 't')"},
  {"local t=setmetatable({},{__add=true});return t+t",0,
   "diag:1: attempt to call a boolean value (metamethod 'add')"},
  {"local t=setmetatable({},{__len=true});return #t",0,
   "diag:1: attempt to call a boolean value (metamethod 'len')"},
  {"local t=setmetatable({},{__call=false});return t()",0,
   "diag:1: attempt to call a boolean value (local 't')"},
  {"return 1/2, 5//0",0,
   "diag:1: attempt to divide by zero"},
  {"return 5%0",0,
   "diag:1: attempt to perform 'n%0'"},
  {"for i=1,10,0 do end",0,
   "diag:1: 'for' step is zero"},
  {"return nil < nil",0,
   "diag:1: attempt to compare two nil values"},
  {"local x\n\n\nreturn x+1",0,
   "diag:4: attempt to perform arithmetic on a nil value (local 'x')"},
  {"local function f()\n local x=nil\n return x+1\nend\nreturn f()",0,
   "diag:3: attempt to perform arithmetic on a nil value (local 'x')"},
  {"local t={}; t[nil]=1",0,
   "diag:1: table index is nil"},
  {"local t={}; t[0/0]=1",0,
   "diag:1: table index is NaN"},
  {"local _ENV=false; return foo",0,
   "diag:1: attempt to index a boolean value (local '_ENV')"},
  {"local ok,e=pcall(function() local x=nil; return x() end); error(e,0)",0,
   "diag:1: attempt to call a nil value (local 'x')"},
  {"error('custom',0)",0,
   "custom"},
  {"error('custom')",0,
   "diag:1: custom"},
  {"return api()",0,
   "attempt to perform arithmetic on a nil value"},
  {"local function f(n) return n+1 end; return f(nil)",0,
   "diag:1: attempt to perform arithmetic on a nil value (local 'n')"},
  {"local t=setmetatable({},{__index=function(t,k) return 1//0 end});return t.x",0,
   "diag:1: attempt to divide by zero"},
  {"local t=setmetatable({},{__index=function(t,k) error('handler') end});return t.x",0,
   "diag:1: handler"},
  {"local x=1.5;return x | 1",1,
   "?:?: number has no integer representation"},
  {"local y={};return y.missing.foo",1,
   "?:?: attempt to index a nil value (field 'missing')"},
};

static int api(lua_State *L) {
  lua_pushnil(L);
  lua_pushinteger(L,1);
  lua_arith(L,LUA_OPADD);
  return 1;
}

typedef struct { char data[4096]; size_t n; } Dump;
static int save(lua_State *L, const void *bytes, size_t n, void *ud) {
  (void)L;
  Dump *d=ud;
  assert(n<=sizeof d->data-d->n);
  if (n) memcpy(d->data+d->n,bytes,n);
  d->n+=n;
  return 0;
}

static void run(lua_State *L, const Case *c, size_t index, int dump) {
  assert(lua_gettop(L)==0);
  int status=luaL_loadbufferx(L,c->src,strlen(c->src),"=diag","t");
  if (status) fprintf(stderr,"Error compiling %zu: %s\n",index,lua_tostring(L,-1));
  assert(status==LUA_OK);
  if (c->strip) {
    Dump d={0};
    assert(lua_dump(L,save,&d,1)==0);
    lua_pop(L,1);
    assert(luaL_loadbufferx(L,d.data,d.n,"=stripped","b")==LUA_OK);
  }
  status=lua_pcall(L,0,LUA_MULTRET,0);
  assert(status==LUA_ERRRUN && lua_gettop(L)==1 && lua_type(L,-1)==LUA_TSTRING);
  size_t n;
  const char *msg=lua_tolstring(L,-1,&n);
  if (dump) { printf("%zu ",index); fwrite(msg,1,n,stdout); putchar('\n'); }
  if (n!=strlen(c->expected) || memcmp(c->expected,msg,n)) {
    fprintf(stderr,"case %zu: %s, expected %s, got %s\n",index,c->src,c->expected,msg);
    assert(0);
  }
  lua_pop(L,1);
  lua_gc(L,LUA_GCCOLLECT);
}

int main(int argc,char **argv) {
  lua_State *L=luaL_newstate();
  assert(L);
  luaL_openselectedlibs(L,LUA_GLIBK|LUA_MATHLIBK|LUA_STRLIBK|LUA_TABLIBK,0);
  lua_register(L,"api",api);
  size_t count=sizeof(cases)/sizeof(cases[0]);
  int dump=argc>1 && !strcmp(argv[1],"--dump");
  for (size_t i=0;i<count;++i) run(L,&cases[i],i,dump);
  lua_close(L);
  printf("runtime diagnostics: %zu cases OK\n",count);
  return 0;
}
