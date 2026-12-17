/* Lua 5.5.1 GC conformance host. Explicit collection cases only use the C API.
 * weak_parts, strings and ephemerons need weak traversal and atomic clearing.
 * The remaining cases also need the full finalizer queue, protected calls,
 * userdata uservalues, warning delivery and shutdown processing.
 */
#include "alloc.h"
#include "lauxlib.h"
#include "lualib.h"
#include <stdio.h>

static void cycle(lua_State *L) {
  int top = lua_gettop(L);
  assert(lua_gc(L, LUA_GCCOLLECT) == 0);
  assert(lua_gettop(L) == top && lua_gc(L, LUA_GCISRUNNING) == 0);
}

static int weak(lua_State *L, const char *mode) {
  lua_createtable(L, 4, 4);
  lua_newtable(L);
  lua_pushstring(L, mode); lua_setfield(L, -2, "__mode");
  lua_setmetatable(L, -2);
  return lua_gettop(L);
}

static int count(lua_State *L, int table) {
  int n = 0;
  lua_pushnil(L);
  while (lua_next(L, table)) {
    assert(!lua_isnil(L, -1));
    lua_pop(L, 1);
    ++n;
  }
  return n;
}

static void weak_parts(lua_State *L, const char *mode, int wk, int wv) {
  int t = weak(L, mode);
  lua_newtable(L);  /* 2, live key */
  lua_newtable(L);  /* 3, live value */
  lua_newtable(L); lua_rawseti(L, t, 1);
  lua_pushvalue(L, 3); lua_rawseti(L, t, 2);
  lua_pushboolean(L, 0); lua_rawseti(L, t, 3);
  lua_newtable(L); lua_setfield(L, t, "hash");
  lua_newtable(L); lua_pushinteger(L, 7); lua_rawset(L, t);
  lua_newtable(L); lua_pushvalue(L, -1); lua_rawset(L, t); /* t[x] = x */
  lua_pushvalue(L, 2); lua_pushvalue(L, 3); lua_rawset(L, t);
  cycle(L);
  assert(count(L, t) == 3 + 2 * !wk + 2 * !wv);
  assert(lua_rawgeti(L, t, 1) == (wv ? LUA_TNIL : LUA_TTABLE)); lua_pop(L, 1);
  lua_rawgeti(L, t, 2); assert(lua_rawequal(L, -1, 3)); lua_pop(L, 1);
  assert(lua_getfield(L, t, "hash") == (wv ? LUA_TNIL : LUA_TTABLE)); lua_pop(L, 1);
  lua_pushvalue(L, 2); lua_rawget(L, t);
  assert(lua_rawequal(L, -1, 3));
  lua_settop(L, 2); /* live key, no separate root for its value */
  cycle(L);
  lua_pushvalue(L, 2);
  assert(lua_rawget(L, t) == (wv ? LUA_TNIL : LUA_TTABLE));
  lua_settop(L, t); /* neither object has an external root */
  cycle(L);
  assert(count(L, t) == 1 + 2 * !wk + 3 * !wv + (!wk && !wv));
  assert(lua_rawgeti(L, t, 3) == LUA_TBOOLEAN && !lua_toboolean(L, -1));
  lua_settop(L, 0);
}

static void checkstring(lua_State *L, const char *bytes, size_t len) {
  size_t n;
  assert(lua_type(L, -1) == LUA_TSTRING);
  const char *p = lua_tolstring(L, -1, &n);
  assert(n == len && !memcmp(p, bytes, n));
  lua_pop(L, 1);
}

static void strings(lua_State *L, const char *mode) {
  /* Keys and values have distinct contents and no roots outside the table.
   * Use embedded zero bytes so comparisons must include the full byte range. */
  const char sk[] = "k\0short", sv[] = "s\0value";
  char lk[512], lv[1024];
  memset(lk, 'K', sizeof(lk)); lk[1] = '\0';
  memset(lv, 'V', sizeof(lv)); lv[1] = '\0';
  int t = weak(L, mode);
  lua_pushlstring(L, sk, sizeof(sk)); lua_pushlstring(L, lv, sizeof(lv)); lua_rawset(L, t);
  lua_pushlstring(L, lk, sizeof(lk)); lua_pushlstring(L, sv, sizeof(sv)); lua_rawset(L, t);
  lua_pushlstring(L, lv, sizeof(lv)); lua_rawseti(L, t, 1);
  lua_pushlstring(L, sv, sizeof(sv)); lua_rawseti(L, t, 2);
  for (int i = 0; i < 3; ++i) {
    cycle(L);
    assert(count(L, t) == 4);
    lua_pushlstring(L, sk, sizeof(sk)); lua_rawget(L, t); checkstring(L, lv, sizeof(lv));
    lua_pushlstring(L, lk, sizeof(lk)); lua_rawget(L, t); checkstring(L, sv, sizeof(sv));
    lua_rawgeti(L, t, 1); checkstring(L, lv, sizeof(lv));
    lua_rawgeti(L, t, 2); checkstring(L, sv, sizeof(sv));
  }
  lua_settop(L, 0);
}

static void ephemerons(lua_State *L) {
  enum { TABLES = 4, LINKS = 36, ROOT = TABLES + 1, KEY = ROOT + 1 };
  for (int i = 0; i < TABLES; ++i) weak(L, "k");
  lua_newtable(L); lua_pushvalue(L, ROOT);
  /* A single rooted ring across four weak-key tables. Each value contains
   * the next key. One pass through the four tables cannot mark this graph. */
  for (int i = 0; i < LINKS; ++i) {
    if (i + 1 == LINKS) lua_pushvalue(L, ROOT);
    else lua_newtable(L);
    lua_pushvalue(L, KEY);
    lua_createtable(L, 2, 0);
    lua_pushvalue(L, KEY+1); lua_rawseti(L, -2, 1);
    lua_pushinteger(L, i); lua_rawseti(L, -2, 2);
    lua_rawset(L, i % TABLES + 1);
    lua_replace(L, KEY);
  }
  lua_pop(L, 1);
  /* A different, unrooted cycle in the same weak tables must disappear. */
  lua_newtable(L); lua_newtable(L);
  lua_pushvalue(L, KEY); lua_pushvalue(L, KEY+1); lua_rawset(L, 1);
  lua_pushvalue(L, KEY+1); lua_pushvalue(L, KEY); lua_rawset(L, 2);
  lua_pop(L, 2);
  cycle(L); cycle(L);
  for (int t = 1; t <= TABLES; ++t) assert(count(L, t) == LINKS / TABLES);
  lua_pushvalue(L, ROOT);
  for (int i = 0; i < LINKS; ++i) {
    lua_pushvalue(L, KEY);
    assert(lua_rawget(L, i % TABLES + 1) == LUA_TTABLE);
    lua_rawgeti(L, -1, 2);
    assert(lua_isinteger(L, -1) && lua_tointeger(L, -1) == i);
    lua_pop(L, 1);
    assert(lua_rawgeti(L, -1, 1) == LUA_TTABLE);
    lua_replace(L, KEY); lua_pop(L, 1);
  }
  assert(lua_rawequal(L, KEY, ROOT));
  lua_settop(L, TABLES);
  cycle(L);
  for (int t = 1; t <= TABLES; ++t) assert(count(L, t) == 0);
  lua_settop(L, 0);
}

enum {
  REVIVE = 1, ONCE, AGAIN, SPAWN, STRING_ERROR, OBJECT_ERROR, FORBIDDEN
};

typedef struct {
  int events[24], n, rearmed;
  char warnings[4][96];
  size_t pending;
  int complete;
} Trace;

static void warning(void *ud, const char *msg, int more) {
  Trace *trace = ud;
  assert(trace->complete < 4);
  size_t n = strlen(msg);
  assert(trace->pending + n < sizeof(trace->warnings[0]));
  memcpy(trace->warnings[trace->complete] + trace->pending, msg, n + 1);
  trace->pending += n;
  if (!more) {
    ++trace->complete;
    trace->pending = 0;
  }
}

static void expect_warnings(const Trace *trace) {
  assert(!trace->pending && trace->complete == 2);
  assert(!strcmp(trace->warnings[0], "error in __gc (error object is not a string)"));
  assert(!strcmp(trace->warnings[1], "error in __gc (gc sentinel)"));
}

static void during_finalization(lua_State *L) {
  assert(lua_type(L, 1) == LUA_TUSERDATA);
  assert(lua_getiuservalue(L, 1, 1) == LUA_TTABLE);
  /* The finalizable object and its child have already disappeared as
   * weak values. They remain valid keys throughout this collection. */
  lua_getfield(L, LUA_REGISTRYINDEX, "wv");
  assert(count(L, 3) == 0);
  lua_getfield(L, LUA_REGISTRYINDEX, "wk");
  assert(count(L, 4) == 3);
  lua_pushvalue(L, 2); lua_rawget(L, 4);
  assert(lua_tointeger(L, -1) == 31); lua_pop(L, 1);
  /* A second convergence after marking pending finalizers must retain
   * wk[object] and wk[wk[object]], even though neither had a live key. */
  lua_pushvalue(L, 1); assert(lua_rawget(L, 4) == LUA_TTABLE);
  lua_rawget(L, 4); assert(lua_tointeger(L, -1) == 17); lua_pop(L, 1);
  lua_getfield(L, LUA_REGISTRYINDEX, "wkv");
  assert(count(L, 5) == 1);
  lua_pushvalue(L, 1); lua_rawget(L, 5);
  assert(lua_tointeger(L, -1) == 35);
  lua_pushvalue(L, 1); lua_setfield(L, LUA_REGISTRYINDEX, "hold");
}

static int finalize(lua_State *L) {
  Trace *trace = lua_touserdata(L, lua_upvalueindex(1));
  assert(trace && lua_gettop(L) == 1 && trace->n < 24);
  assert(lua_gc(L, LUA_GCISRUNNING) == -1);  /* no collector reentry */
  assert(lua_checkstack(L, 512));
  int id;
  if (lua_istable(L, 1)) {
    lua_rawgeti(L, 1, 1); id = (int)lua_tointeger(L, -1); lua_pop(L, 1);
  } else {
    assert(lua_type(L, 1) == LUA_TUSERDATA);
    id = *(int *)lua_touserdata(L, 1);
  }
  trace->events[trace->n++] = id;
  switch (id) {
    case REVIVE: during_finalization(L); break;
    case ONCE: break;
    case AGAIN:
      if (!trace->rearmed++) {
        assert(lua_getmetatable(L, 1));
        lua_setmetatable(L, 1); /* explicitly mark again for the next cycle */
      }
      break;
    case SPAWN:  /* lua_close must not accept new finalizers */
      lua_newtable(L);
      lua_pushinteger(L, FORBIDDEN); lua_rawseti(L, -2, 1);
      assert(lua_getmetatable(L, 1)); lua_setmetatable(L, 2);
      break;
    case STRING_ERROR: lua_pushliteral(L, "gc sentinel"); return lua_error(L);
    case OBJECT_ERROR: lua_newtable(L); return lua_error(L);
    default: assert(0 && "unexpected finalizer");
  }
  return 0;
}

static void finalizer(lua_State *L, Trace *trace) {
  lua_pushlightuserdata(L, trace);
  lua_pushcclosure(L, finalize, 1);
  lua_setfield(L, -2, "__gc");
}

static int object(lua_State *L, int id, int userdata) {
  if (userdata) {
    int *p = lua_newuserdatauv(L, sizeof(*p), 1);
    *p = id;
  } else {
    lua_newtable(L);
    lua_pushinteger(L, id); lua_rawseti(L, -2, 1);
  }
  return lua_gettop(L);
}

static void mark(lua_State *L, int obj, Trace *trace) {
  lua_newtable(L); finalizer(L, trace);
  lua_setmetatable(L, obj);
}

static void resurrection(lua_State *L, Trace *trace) {
  int wv = weak(L, "v"), wk = weak(L, "k"), wkv = weak(L, "kv");
  lua_pushvalue(L, wv); lua_setfield(L, LUA_REGISTRYINDEX, "wv");
  lua_pushvalue(L, wk); lua_setfield(L, LUA_REGISTRYINDEX, "wk");
  lua_pushvalue(L, wkv); lua_setfield(L, LUA_REGISTRYINDEX, "wkv");
  int obj = object(L, REVIVE, 1);
  mark(L, obj, trace);
  lua_pushvalue(L, obj); lua_rawseti(L, wv, 1);
  lua_pushvalue(L, obj); lua_rawseti(L, wkv, 2);
  lua_pushvalue(L, obj); lua_pushinteger(L, 35); lua_rawset(L, wkv);
  lua_newtable(L); /* uservalue */
  lua_pushvalue(L, -1); lua_rawseti(L, wv, 2);
  lua_pushvalue(L, -1); lua_pushinteger(L, 31); lua_rawset(L, wk);
  assert(lua_setiuservalue(L, obj, 1));
  lua_newtable(L); /* only reachable through wk[obj] */
  lua_pushvalue(L, -1); lua_pushinteger(L, 17); lua_rawset(L, wk);
  lua_pushvalue(L, obj); lua_pushvalue(L, -2); lua_rawset(L, wk);
  lua_settop(L, wkv);
  cycle(L);
  assert(trace->n == 1 && trace->events[0] == REVIVE);
  cycle(L);
  assert(count(L, wv) == 0 && count(L, wk) == 3 && count(L, wkv) == 1);
  assert(lua_getfield(L, LUA_REGISTRYINDEX, "hold") == LUA_TUSERDATA);
  assert(*(int *)lua_touserdata(L, -1) == REVIVE);
  lua_pop(L, 1);
  lua_pushnil(L); lua_setfield(L, LUA_REGISTRYINDEX, "hold");
  cycle(L); cycle(L);
  assert(!count(L, wk) && !count(L, wkv) && trace->n == 1);

  obj = object(L, ONCE, 0); mark(L, obj, trace);
  lua_pushvalue(L, obj); lua_rawseti(L, wv, 1);
  lua_pushvalue(L, obj); lua_pushinteger(L, 4); lua_rawset(L, wk);
  lua_pop(L, 1);
  cycle(L);
  assert(!count(L, wv) && count(L, wk) == 1);
  assert(trace->n == 2 && trace->events[1] == ONCE);
  cycle(L);
  assert(!count(L, wk) && trace->n == 2);
  lua_settop(L, 0);
}

static void registration(lua_State *L, Trace *trace) {
  int obj = object(L, FORBIDDEN, 0);
  lua_newtable(L); lua_pushvalue(L, -1); lua_setmetatable(L, obj);
  finalizer(L, trace); /* attaching __gc later does not register the object */
  lua_settop(L, 0);
  obj = object(L, FORBIDDEN, 0);
  mark(L, obj, trace);
  assert(lua_getmetatable(L, obj));
  lua_pushnil(L); lua_setfield(L, -2, "__gc"); /* absent when invoked */
  lua_settop(L, 0);
  obj = object(L, FORBIDDEN, 0);
  weak(L, "v"); finalizer(L, trace);
  lua_setmetatable(L, obj); /* __gc closure is itself only a weak value */
  lua_settop(L, 0);
  cycle(L); cycle(L);
  assert(!trace->n && !trace->complete);
  obj = object(L, AGAIN, 0);
  mark(L, obj, trace); mark(L, obj, trace); /* already pending */
  lua_pop(L, 1);
  cycle(L); assert(trace->n == 1 && trace->events[0] == AGAIN);
  cycle(L); assert(trace->n == 2 && trace->events[1] == AGAIN);
  cycle(L); assert(trace->n == 2);
}

static void errors_and_order(lua_State *L, Trace *trace, int closing) {
  /* Create in a different order from registration. The last object marked
   * for finalization runs first, and errors cannot skip the remaining ones. */
  int bad = object(L, OBJECT_ERROR, 0);
  int last = object(L, ONCE, 1);
  int msg = object(L, STRING_ERROR, 1);
  mark(L, last, trace); mark(L, msg, trace); mark(L, bad, trace);
  if (closing) {
    int first = object(L, SPAWN, 0);
    mark(L, first, trace);
    lua_createtable(L, 4, 0);
    for (int i = 1; i <= 4; ++i) { lua_pushvalue(L, i); lua_rawseti(L, -2, i); }
    lua_setfield(L, LUA_REGISTRYINDEX, "keep");
    lua_settop(L, 0);
    cycle(L);
    assert(!trace->n && !trace->complete);
    lua_close(L);
    assert(trace->n == 4 && trace->events[0] == SPAWN);
  } else {
    lua_settop(L, 0); lua_pushinteger(L, 99);
    cycle(L); cycle(L);
    assert(lua_tointeger(L, 1) == 99 && trace->n == 3);
    lua_close(L);
    assert(trace->n == 3);
  }
  assert(trace->events[closing] == OBJECT_ERROR);
  assert(trace->events[closing + 1] == STRING_ERROR);
  assert(trace->events[closing + 2] == ONCE);
  expect_warnings(trace);
}

enum Scenario { WEAK, RESURRECTION, REGISTRATION, ERRORS, SHUTDOWN };

static void check(unsigned seed, enum Scenario scenario) {
  Ledger mem = {0};
  Trace trace = {0};
  lua_State *L = lua_newstate(tracked_alloc, &mem, seed);
  assert(L);
  lua_setwarnf(L, warning, &trace);
  assert(lua_gc(L, LUA_GCSTOP) == 0); /* only explicit full cycles */
  if (scenario == WEAK) {
    weak_parts(L, "k", 1, 0); weak_parts(L, "v", 0, 1);
    weak_parts(L, "kv", 1, 1); weak_parts(L, "", 0, 0);
    strings(L, "k"); strings(L, "v"); strings(L, "kv");
    ephemerons(L);
    lua_close(L);
  } else if (scenario == RESURRECTION || scenario == REGISTRATION) {
    if (scenario == RESURRECTION) resurrection(L, &trace);
    else registration(L, &trace);
    lua_close(L);
    assert(trace.n == 2 && !trace.complete && !trace.pending);
  } else errors_and_order(L, &trace, scenario == SHUTDOWN);
  assert(!mem.live && !mem.bytes);
}

static void automatic(void) {
  lua_State *L = luaL_newstate();
  assert(L);
  luaL_openselectedlibs(L,LUA_GLIBK,0);
  assert(luaL_dostring(L,
    "local t=setmetatable({}, {__mode='v'}); local n=0;"
    "local mt={__gc=function(o) assert(o.val==o);"
    " assert(collectgarbage('isrunning')==nil); n=n+1 end};"
    "for i=1,10000 do local z=setmetatable({},mt);z.val=z;t[i]=z end;"
    "assert(n>0); collectgarbage();collectgarbage();"
    "assert(n==10000 and next(t)==nil)") == LUA_OK);
  lua_close(L);
}

static void interrupted_mark(void) {
  lua_State *L=luaL_newstate();
  assert(L);
  luaL_openselectedlibs(L,LUA_GLIBK,0);
  assert(luaL_dostring(L,
    "local gc=collectgarbage;gc('incremental');gc('stop');"
    "gc('param','stepsize',64);gc('param','stepmul',100);"
    "local count=0;local mt={};mt.__gc=function(o)"
    " count=count+1;if count<3 then setmetatable(o,mt) end end;"
    "gc();do local o=setmetatable({},mt) end;"
    "assert(not gc('step') and count==0);gc();assert(count==1);"
    "gc();assert(count==2);gc();gc();assert(count==3)") == LUA_OK);
  lua_close(L);
}

int main(void) {
  interrupted_mark();
  automatic();
  for (unsigned seed = 1; seed <= 3; ++seed)
    for (enum Scenario s = WEAK; s <= SHUTDOWN; ++s) check(seed, s);
  puts("weak tables, ephemerons, finalization, resurrection, warnings and close order OK");
}
