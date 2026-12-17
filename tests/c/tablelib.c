#include "alloc.h"
#include "lauxlib.h"
#include "lualib.h"
#include <stdio.h>

static void load(lua_State *L, const char *src) {
  lua_settop(L, 0);
  lua_gc(L, LUA_GCCOLLECT);
  int rc = luaL_loadstring(L, src);
  if (rc) fprintf(stderr, "load failed: %s\n%s\n", lua_tostring(L, -1), src);
  assert(rc == LUA_OK);
}

static void run(lua_State *L, const char *src, int n) {
  load(L, src);
  int rc = lua_pcall(L, 0, LUA_MULTRET, 0);
  if (rc || lua_gettop(L) != n) {
    const char *msg = rc ? lua_tostring(L, -1) : NULL;
    fprintf(stderr, "rc=%d top=%d: %s\n%s\n", rc, lua_gettop(L), msg ? msg : "", src);
  }
  assert(rc == LUA_OK && lua_gettop(L) == n);
}

static void number(lua_State *L, int i, lua_Integer n) {
  assert(lua_isinteger(L, i) && lua_tointeger(L, i) == n);
}

static void text(lua_State *L, int i, const char *s) {
  size_t len;
  assert(lua_type(L, i) == LUA_TSTRING);
  const char *p = lua_tolstring(L, i, &len);
  if (strlen(s) != len || memcmp(p, s, len)) fprintf(stderr, "'%s' expected, got '%s'\n", s, p);
  assert(strlen(s) == len && !memcmp(p, s, len));
}

static int setmt(lua_State *L) {
  lua_settop(L, 2);
  lua_setmetatable(L, 1);
  return 1;
}

static int fail(lua_State *L) {
  lua_settop(L, 1);
  return lua_error(L);
}

static int collect(lua_State *L) {
  /* A callback can relocate the stack and collect transient values. */
  assert(lua_checkstack(L, 5000));
  lua_gc(L, LUA_GCCOLLECT);
  return 0;
}

static int descending(lua_State *L) {
  lua_Integer count = lua_tointeger(L, lua_upvalueindex(1));
  lua_pushinteger(L, count + 1);
  lua_replace(L, lua_upvalueindex(1));
  collect(L);
  lua_pushboolean(L, lua_tointeger(L, 1) > lua_tointeger(L, 2));
  return 1;
}

static void basic(lua_State *L) {
  run(L, "local t=table.create(10000,8); table.insert(t,'b'); table.insert(t,1,'a'); "
         "table.insert(t,'d'); table.insert(t,3,'c'); local x=table.remove(t,2); "
         "local y=table.remove(t); return x,y,#t,table.concat(t,':')", 4);
  text(L, 1, "b"); text(L, 2, "d"); number(L, 3, 2); text(L, 4, "a:c");
  run(L, "local a={[0]=5}; local x=table.remove(a); "
         "return x,a[0],table.remove({1,2},3),table.pack().n", 4);
  number(L, 1, 5); assert(lua_isnil(L, 2) && lua_isnil(L, 3)); number(L, 4, 0);
  run(L, "local a=table.pack(nil,3,nil,false,nil); collect(); "
         "return a.n,table.unpack(a,1,a.n)", 6);
  number(L, 1, 5); number(L, 3, 3);
  assert(lua_isnil(L, 2) && lua_isnil(L, 4) && lua_isnil(L, 6));
  assert(lua_isboolean(L, 5) && !lua_toboolean(L, 5));
  run(L, "return table.unpack({},11,10)", 0);
  run(L, "local n=0x7fffffffffffffff; return table.unpack({[n]=12},n-1,n)", 2);
  assert(lua_isnil(L, 1)); number(L, 2, 12);
  run(L, "local n=0x8000000000000000; return table.unpack({[n]=12,[n+1]=23},n,n+1)", 2);
  number(L, 1, 12); number(L, 2, 23);
  run(L, "return table.concat({1,2.0,3},4),table.concat({},'-',3,2),"
         "table.concat({'a\\0b','c'},'\\0')", 3);
  text(L, 1, "142.043"); text(L, 2, "");
  size_t len;
  const char *p = lua_tolstring(L, 3, &len);
  assert(len == 5 && !memcmp(p, "a\0b\0c", 5));
  run(L, "local a={10,20,30}; local b=table.move(a,1,3,2); "
         "local c=table.move(a,2,4,1,{}); table.move(c,1,3,2,c); "
         "table.move(c,2,4,1); return a==b,table.concat(a,','),table.concat(c,',')", 3);
  assert(lua_toboolean(L, 1)); text(L, 2, "10,10,20,30"); text(L, 3, "10,20,30,30");
  run(L, "local x=0x7fffffffffffffff; local y=0x8000000000000000; "
         "local t=table.move({[x]=99},x,x,y,{}); table.move(t,y,y,x); "
         "return t[y],t[x],table.move({},2,1,1,t)==t", 3);
  number(L, 1, 99); number(L, 2, 99); assert(lua_toboolean(L, 3));
}

static void callbacks(lua_State *L) {
  run(L, "local a={4,3,2,1}; local log=''; "
         "table.sort(a,function(x,y) log=log..x..y; return x<y end); "
         "return table.concat(a),log", 2);
  text(L, 1, "1234"); text(L, 2, "14314323333221");
  run(L, "local a={2,1,4,3}; table.sort(a,descending); return table.concat(a)", 1);
  text(L, 1, "4321");
  lua_getglobal(L, "descending");
  assert(lua_getupvalue(L, -1, 1) && lua_tointeger(L, -1) > 0);
  run(L, "local m={__lt=function(a,b) collect(); return a.x<b.x end}; "
         "local a={}; for i=1,12 do a[i]=setmt({x=13-i},m) end; table.sort(a); "
         "return a[1].x,a[6].x,a[12].x", 3);
  number(L, 1, 1); number(L, 2, 6); number(L, 3, 12);
  run(L, "local a={'Jan','Feb','Mar','Apr'}; table.sort(a); return table.concat(a,',')", 1);
  text(L, 1, "Apr,Feb,Jan,Mar");
  run(L, "table.sort({},true); table.sort({1},false); "
         "table.sort(setmt({}, {__len=function()return -1 end}),false)", 0);

  /* Comparisons use objects freshly created by __index. They are held
   * by neither the proxy nor the backing array during the next callback. */
  run(L, "local data={6,2,3,1,5,4}; local p=setmt({}, {"
         "__len=function()return #data end,"
         "__index=function(_,k) collect(); return {x=data[k]} end,"
         "__newindex=function(_,k,v) collect(); data[k]=v.x end}); "
         "table.sort(p,function(a,b) collect(); return a.x<b.x end); "
         "return table.concat(data)", 1);
  text(L, 1, "123456");

  run(L, "local raw={2,3,4}; local p=setmt({}, {"
         "__len=function()return #raw end,"
         "__index=function(_,k)collect(); return raw[k] end,"
         "__newindex=function(_,k,v)collect(); raw[k]=v end}); "
         "table.insert(p,1,1); local v=table.remove(p,3); "
         "return v,table.concat(p,','),table.unpack(p)", 5);
  number(L, 1, 3); text(L, 2, "1,2,4");
  number(L, 3, 1); number(L, 4, 2); number(L, 5, 4);

  run(L, "local log=''; local m={__eq=function() log=log..'='; return true end,"
         "__index=function(_,k)log=log..k; return k end,"
         "__newindex=function(_,k,v)log=log..':'..k end}; "
         "local a,b=setmt({},m),setmt({},m); table.move(a,1,3,2,b); "
         "table.move(a,1,2,5,b);return log", 1);
  text(L, 1, "=3:42:31:21:52:6");

  run(L, "setmt(0,{__index=function(_,i)return i*10 end,__len=function() return '3' end}); "
         "local a=table.concat(0,':'); setmt(0,nil); "
         "setmt('',{__index=function(_,i)return i end}); local b=table.concat('abc'); "
         "setmt('',nil); return a,b", 2);
  text(L, 1, "10:20:30"); text(L, 2, "123");
}

static lua_Integer from, to;
static int first_read(lua_State *L) {
  from = lua_tointeger(L, 2);
  lua_pushinteger(L, 42);
  return 1;
}
static int first_write(lua_State *L) {
  to = lua_tointeger(L, 2);
  number(L, 3, 42);
  return fail(L);
}

static void long_moves(lua_State *L) {
  const lua_Integer min = LUA_MININTEGER, max = LUA_MAXINTEGER;
  const lua_Integer tests[][5] = {
    {1, max, 0, 1, 0}, {0, max-1, 1, max-1, max},
    {min, -2, -5, -2, max-6}, {min+1, -1, -2, -1, max-3},
    {min, -2, 0, min, 0}, {min+1, -1, 1, min+1, 1}
  };
  lua_settop(L, 0);
  lua_newtable(L); lua_newtable(L);
  lua_pushcfunction(L, first_read); lua_setfield(L, 2, "__index");
  lua_pushcfunction(L, first_write); lua_setfield(L, 2, "__newindex");
  lua_setmetatable(L, 1);
  lua_getglobal(L, "table");
  for (size_t i = 0; i < sizeof(tests)/sizeof(tests[0]); ++i) {
    lua_getfield(L, 2, "move");
    lua_pushvalue(L, 1);
    for (int j = 0; j < 3; ++j) lua_pushinteger(L, tests[i][j]);
    assert(lua_pcall(L, 4, 1, 0) == LUA_ERRRUN && lua_rawequal(L, 1, -1));
    assert(from == tests[i][3] && to == tests[i][4]);
    lua_pop(L, 1);
  }
}

static void errors(lua_State *L) {
  static const struct { const char *src, *message; } cases[] = {
    {"return table.create(-1)", "out of range"},
    {"return table.create(0,0x80000000)", "out of range"},
    {"return table.create(0,0x7fffffff)", "table overflow"},
    {"table.insert({},1,2,3)", "wrong number of arguments"},
    {"table.insert({1},3,5)", "position out of bounds"},
    {"return table.remove({1},0)", "position out of bounds"},
    {"return table.concat({},false)", "string expected, got boolean"},
    {"return table.concat({1,true})", "invalid value (boolean) at index 2"},
    {"return table.concat({},'',-1,-1)", "invalid value (nil) at index -1"},
    {"return table.move(1,1,2,1)", "table expected"},
    {"return table.move({},0,0x7fffffffffffffff,1)", "too many elements to move"},
    {"return table.move({},1,2,0x7fffffffffffffff)", "destination wrap around"},
    {"return table.unpack({},0x8000000000000000,0x7fffffffffffffff)", "too many results"},
    {"return table.unpack({},1,0x7fffffff)", "too many results"},
    {"return table.unpack({},1,1000001)", "too many results"},
    {"return table.unpack(setmt({}, {__len=function() return 'abc' end}))",
     "object length is not an integer"},
    {"table.sort({1,2},false)", "function expected, got boolean"},
    {"table.sort(setmt({}, {__len=function() return 0x7fffffff end}))", "array too big"},
    {"table.sort({1,2,3,4},function() return true end)", "invalid order function"},
    {"table.sort({1,2,3,4,5,6},function() return true end)", "invalid order function"}
  };
  for (size_t i = 0; i < sizeof(cases)/sizeof(cases[0]); ++i) {
    load(L, cases[i].src);
    int rc = lua_pcall(L, 0, LUA_MULTRET, 0);
    const char *msg = lua_tostring(L, -1);
    if (rc != LUA_ERRRUN || !msg || !strstr(msg, cases[i].message))
      fprintf(stderr, "%s: rc=%d '%s'\n", cases[i].src, rc, msg ? msg : "");
    assert(rc == LUA_ERRRUN && msg && strstr(msg, cases[i].message));
  }
  const char *throws[] = {
    "marker={}; table.sort({4,3,2,1},function() fail(marker) end)",
    "marker={}; table.move(setmt({},{__index=function()fail(marker)end}),1,2,1,{})",
    "marker={}; table.concat(setmt({}, {__len=function()return 500 end,"
    "__index=function(_,k)if k==500 then fail(marker) end;return 'abcd' end}),',')"
  };
  for (size_t i = 0; i < sizeof(throws)/sizeof(throws[0]); ++i) {
    load(L, throws[i]);
    assert(lua_pcall(L, 0, 0, 0) == LUA_ERRRUN);
    lua_getglobal(L, "marker");
    assert(lua_istable(L, 1) && lua_rawequal(L, 1, 2));
  }
}

static void pressure(lua_State *L, Ledger *mem) {
  /* Keep transient tables below alloc.h's fixed 512-block ledger. */
  run(L, "local count,good=0,true; local function perm(a,n) "
         "if n==1 then local b={table.unpack(a)}; table.sort(b); "
         "for i=2,#a do if b[i]<b[i-1] then good=false end end; count=count+1; "
         "if count%64==0 then collect() end; "
         "else for i=1,n do a[i],a[n]=a[n],a[i]; perm(a,n-1); "
         "a[i],a[n]=a[n],a[i] end end end; "
         "perm({1,2,3,4,5,6},6); perm({2,2,3,3,5,6},6); return count,good", 2);
  number(L, 1, 1440); assert(lua_toboolean(L, 2));
  run(L, "local t=table.create(16384); for i=1,16384 do t[i]=16385-i end; "
         "table.sort(t); return table.unpack(t)", 16384);
  for (int i = 1; i <= 16384; ++i) number(L, i, i);
  run(L, "local t={}; for i=1,1000 do t[i]=false end; "
         "table.sort(t,function()return nil end); return #t,t[500]", 2);
  number(L, 1, 1000); assert(lua_isboolean(L, 2) && !lua_toboolean(L, 2));
  run(L, "local t={}; for i=1,4096 do t[i]='abcd' end; return t", 1);
  lua_getglobal(L, "table");
  for (int attempt = 1; attempt <= 3; ++attempt) {
    lua_getfield(L, 2, "concat");
    lua_pushvalue(L, 1);
    if (attempt < 3) mem->fail_at = mem->allocations + attempt;
    int rc = lua_pcall(L, 1, 1, 0);
    mem->fail_at = 0;
    if (attempt < 3) assert(rc == LUA_ERRMEM && lua_type(L, -1) == LUA_TSTRING);
    else assert(rc == LUA_OK && lua_rawlen(L, -1) == 16384);
    lua_pop(L, 1);
  }
}

int main(void) {
  Ledger mem = {0};
  lua_State *L = lua_newstate(tracked_alloc, &mem, 23);
  assert(L && luaopen_table(L) == 1);
  lua_setglobal(L, LUA_TABLIBNAME);
  lua_pushcfunction(L, setmt); lua_setglobal(L, "setmt");
  lua_pushcfunction(L, fail); lua_setglobal(L, "fail");
  lua_pushcfunction(L, collect); lua_setglobal(L, "collect");
  lua_pushinteger(L, 0); lua_pushcclosure(L, descending, 1); lua_setglobal(L, "descending");
  basic(L);
  callbacks(L);
  long_moves(L);
  errors(L);
  pressure(L, &mem);
  lua_close(L);
  assert(!mem.bytes && !mem.live);
  puts("table creation, packing, moves, concat, sort, callbacks and OOM OK");
}
