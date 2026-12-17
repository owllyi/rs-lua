/* Lua 5.5 GC parameters and collectgarbage. The default suite checks actual
 * collection on mode transitions, zero-work steps and finalizer reentry.
 * --api-only omits those collector-dependent checks. */
#include "alloc.h"
#include "lauxlib.h"
#include "lualib.h"
#include <limits.h>
#include <stdio.h>

static const struct {
  int index;
  const char *name;
  int input, reported;
} params[] = {
  {LUA_GCPMINORMUL, "minormul", 20, 20},
  {LUA_GCPMAJORMINOR, "majorminor", 50, 50},
  {LUA_GCPMINORMAJOR, "minormajor", 70, 68},
  {LUA_GCPPAUSE, "pause", 250, 250},
  {LUA_GCPSTEPMUL, "stepmul", 200, 200},
  {LUA_GCPSTEPSIZE, "stepsize", 200 * (5 * sizeof(void *) + 8),
                               200 * (5 * sizeof(void *) + 8)}
};

static int get(lua_State *L, int index) {
  return lua_gc(L, LUA_GCPARAM, index, -1);
}

static void defaults(lua_State *L) {
  for (int i = 0; i < LUA_GCPN; ++i) {
    assert(params[i].index == i);
    assert(get(L, i) == params[i].reported);
  }
}

static void c_params(lua_State *L) {
  static const struct { int input, reported; } limits[] = {
    {0,0}, {1,1}, {2,2}, {11,11}, {12,12}, {13,13}, {16,16}, {25,25},
    {33,32}, {34,34}, {69,68}, {70,68}, {71,68}, {99,96}, {100,100},
    {101,100}, {127,125}, {128,125}, {200,200}, {250,250}, {256,250},
    {999,950}, {1000,1000}, {1024,1000}, {5000,5000}, {30000,28800},
    {396799,384000}, {396800,396800}, {396801,396800}, {INT_MAX,396800}
  };
  defaults(L);
  for (int i = 0; i < LUA_GCPN; ++i) {
    int old = params[i].reported;
    for (size_t j = 0; j < sizeof(limits)/sizeof(limits[0]); ++j) {
      assert(lua_gc(L, LUA_GCPARAM, i, limits[j].input) == old);
      old = limits[j].reported;
      assert(get(L, i) == old);
      assert(lua_gc(L, LUA_GCPARAM, i, INT_MIN) == old);
      assert(lua_gc(L, LUA_GCPARAM, i, -2) == old);
    }
    assert(lua_gc(L, LUA_GCPARAM, i, params[i].input) == old);
    defaults(L);
  }
  assert(lua_gettop(L) == 0);
}

static void mode_scope(lua_State *L) {
  Ledger mem = {0};
  lua_State *other = lua_newstate(tracked_alloc, &mem, 18);
  assert(other);
  lua_State *child = lua_newthread(L);
  assert(child);
  assert(lua_gc(L, LUA_GCISRUNNING) == 1);
  assert(lua_gc(L, LUA_GCSTOP) == 0);
  assert(lua_gc(child, LUA_GCISRUNNING) == 0);
  assert(lua_gc(child, LUA_GCPARAM, LUA_GCPPAUSE, 999) == 250);
  assert(get(L, LUA_GCPPAUSE) == 950);
  assert(lua_gc(child, LUA_GCGEN) == LUA_GCINC);
  assert(lua_gc(L, LUA_GCGEN) == LUA_GCGEN);
  assert(lua_gc(L, LUA_GCINC) == LUA_GCGEN);
  assert(lua_gc(child, LUA_GCINC) == LUA_GCINC);
  assert(get(child, LUA_GCPPAUSE) == 950);
  assert(lua_gc(L, LUA_GCISRUNNING) == 0);
  assert(lua_gc(other, LUA_GCISRUNNING) == 1);
  assert(lua_gc(other, LUA_GCINC) == LUA_GCINC);
  defaults(other);
  lua_close(other);
  assert(!mem.live && !mem.bytes);
  assert(lua_gc(L, LUA_GCPARAM, LUA_GCPPAUSE, 250) == 950);
  assert(lua_gc(L, LUA_GCRESTART) == 0);
  lua_pop(L, 1);
  defaults(L);
}

static void integer(lua_State *L, int slot, lua_Integer expected) {
  assert(lua_isinteger(L, slot) && lua_tointeger(L, slot) == expected);
}

static void text(lua_State *L, int slot, const char *expected) {
  assert(lua_type(L, slot) == LUA_TSTRING);
  if (strcmp(lua_tostring(L, slot), expected)) {
    fprintf(stderr, "expected [%s], got [%s]\n", expected, lua_tostring(L, slot));
    abort();
  }
}

static void script(lua_State *L, const char *code, int n, const char *why) {
  lua_settop(L, 0);
  lua_gc(L, LUA_GCCOLLECT);
  assert(luaL_loadbuffer(L, code, strlen(code), "=gcparams") == LUA_OK);
  int status = lua_pcall(L, 0, LUA_MULTRET, 0);
  assert(lua_gettop(L) == n);
  if (why) {
    assert(status == LUA_ERRRUN);
    text(L, 1, why);
  } else assert(status == LUA_OK);
}

#define RUN(code,n) script(L, code, n, NULL)
#define BAD(code,n,reason) script(L, code, 1, \
  "gcparams:1: bad argument #" #n " to 'collectgarbage' (" reason ")")

static void lua_options(lua_State *L) {
  RUN("return collectgarbage(),collectgarbage(nil),collectgarbage('collect',{})", 3);
  for (int i = 1; i <= 3; ++i) integer(L, i, 0);
  RUN("return collectgarbage('count'),collectgarbage('isrunning')", 2);
  assert(lua_type(L, 1) == LUA_TNUMBER && !lua_isinteger(L, 1) && lua_tonumber(L, 1) > 0);
  assert(lua_isboolean(L, 2) && lua_toboolean(L, 2));
  RUN("return collectgarbage('stop'),collectgarbage('isrunning'),"
      "collectgarbage('step'),collectgarbage('step',nil),collectgarbage('step',-1),"
      "collectgarbage('step','128'),collectgarbage('isrunning'),"
      "collectgarbage('restart'),collectgarbage('isrunning')", 9);
  integer(L, 1, 0); integer(L, 8, 0);
  for (int i = 2; i <= 7; ++i) assert(lua_isboolean(L, i));
  assert(!lua_toboolean(L, 2) && !lua_toboolean(L, 7));
  assert(lua_isboolean(L, 9) && lua_toboolean(L, 9));
  RUN("return collectgarbage('generational',false,'ignored'),"
      "collectgarbage('generational'),collectgarbage('incremental',{},0),"
      "collectgarbage('incremental')", 4);
  text(L, 1, "incremental"); text(L, 2, "generational");
  text(L, 3, "generational"); text(L, 4, "incremental");
  defaults(L);
}

static void lua_params(lua_State *L) {
  for (int i = 0; i < LUA_GCPN; ++i) {
    lua_settop(L, 0);
    lua_getglobal(L, "collectgarbage");
    lua_pushliteral(L, "param"); lua_pushstring(L, params[i].name); lua_pushinteger(L, 999);
    assert(lua_pcall(L, 3, LUA_MULTRET, 0) == LUA_OK && lua_gettop(L) == 1);
    integer(L, 1, params[i].reported);
    assert(get(L, i) == 950);
    assert(lua_gc(L, LUA_GCPARAM, i, params[i].input) == 950);
  }
  RUN("return collectgarbage('param','pause'),collectgarbage('param','pause',nil),"
      "collectgarbage('param\\0suffix','pause\\0suffix','0x64'),"
      "collectgarbage('param','pause',-5),collectgarbage('param','pause',0),"
      "collectgarbage('param','pause',250,'ignored')", 6);
  integer(L, 1, 250); integer(L, 2, 250); integer(L, 3, 250);
  integer(L, 4, 100); integer(L, 5, 100); integer(L, 6, 0);
  /* Values narrow to the low C int before testing for read-only queries. */
  RUN("return collectgarbage('param','stepmul',2147483648),"
      "collectgarbage('param','stepmul',4294967396),"
      "collectgarbage('param','stepmul',4294967295),"
      "collectgarbage('param','stepmul',-4294967046),"
      "collectgarbage('param','stepmul',2147483647),"
      "collectgarbage('param','stepmul',200)", 6);
  integer(L, 1, 200); integer(L, 2, 200); integer(L, 3, 100);
  integer(L, 4, 100); integer(L, 5, 250); integer(L, 6, 396800);
  defaults(L);
}

static void invalid(lua_State *L) {
  BAD("return collectgarbage('countb')", 1, "invalid option 'countb'");
  BAD("return collectgarbage('setpause',20)", 1, "invalid option 'setpause'");
  BAD("return collectgarbage(false)", 1, "string expected, got boolean");
  BAD("return collectgarbage(12)", 1, "invalid option '12'");
  BAD("return collectgarbage('param')", 2, "string expected, got no value");
  BAD("return collectgarbage('param',nil)", 2, "string expected, got nil");
  BAD("return collectgarbage('param',{})", 2, "string expected, got table");
  BAD("return collectgarbage('param','unknown\\0tail')", 2, "invalid option 'unknown'");
  BAD("return collectgarbage('param','minormul',false)", 3, "number expected, got boolean");
  BAD("return collectgarbage('param','minormul','bad')", 3, "number expected, got string");
  BAD("return collectgarbage('param','stepmul',0.25)", 3, "number has no integer representation");
  BAD("return collectgarbage('step',{})", 2, "number expected, got table");
  BAD("return collectgarbage('step','1.5')", 2, "number has no integer representation");
  lua_settop(L, 0);
  lua_getglobal(L, "collectgarbage"); lua_pushliteral(L, "param");
  lua_pushliteral(L, "bad");
  assert(lua_pcall(L, 2, 1, 0) == LUA_ERRRUN);
  text(L, 1, "bad argument #2 to 'collectgarbage' (invalid option 'bad')");
  defaults(L);
  lua_settop(L, 0);
}

static void *release(void *ud, void *p, size_t old, size_t size) {
  (void)p; (void)old;
  assert(!size);
  ++*(int *)ud;
  return NULL;
}

static void drop_string(lua_State *L, int *released) {
  static const char sample[] = "unreachable";
  lua_pushexternalstring(L, sample, sizeof(sample)-1, release, released);
  lua_pop(L, 1);
}

/* A mode flag alone cannot pass this check. Entering generational mode
 * performs an actual traversal and sweep, even while auto-GC is stopped. */
static void collector(lua_State *L) {
  int released = 0;
  lua_gc(L, LUA_GCSTOP);
  lua_gc(L, LUA_GCCOLLECT);
  drop_string(L, &released);
  assert(!released && lua_gc(L, LUA_GCGEN) == LUA_GCINC);
  assert(released == 1);
  drop_string(L, &released);
  assert(lua_gc(L, LUA_GCGEN) == LUA_GCGEN && released == 1);
  lua_gc(L, LUA_GCSTEP, (size_t)0);
  assert(released == 2);
  assert(lua_gc(L, LUA_GCINC) == LUA_GCGEN);
  lua_gc(L, LUA_GCCOLLECT);
  assert(lua_gc(L, LUA_GCPARAM, LUA_GCPSTEPMUL, 0) == 200);
  drop_string(L, &released);
  assert(lua_gc(L, LUA_GCSTEP, (size_t)0) == 1 && released == 3);
  assert(lua_gc(L, LUA_GCPARAM, LUA_GCPSTEPMUL, 200) == 0);
  assert(lua_gc(L, LUA_GCPARAM, LUA_GCPSTEPSIZE, 0) == params[LUA_GCPSTEPSIZE].reported);
  drop_string(L, &released);
  assert(lua_gc(L, LUA_GCSTEP, (size_t)0) == 1 && released == 4);
  assert(lua_gc(L, LUA_GCPARAM, LUA_GCPSTEPSIZE, params[LUA_GCPSTEPSIZE].input) == 0);
  assert(!lua_gc(L, LUA_GCISRUNNING));
  lua_gc(L, LUA_GCRESTART);
}

static int finalized;
static int blocked(lua_State *L) {
  static const char *const options[] = {
    "stop", "restart", "collect", "count", "step", "isrunning",
    "generational", "incremental", "param"
  };
  ++finalized;
  for (int i = LUA_GCSTOP; i <= LUA_GCPARAM; ++i) {
    if (i == LUA_GCSTEP) assert(lua_gc(L, i, (size_t)0) == -1);
    else if (i == LUA_GCPARAM) assert(lua_gc(L, i, LUA_GCPPAUSE, 999) == -1);
    else assert(lua_gc(L, i) == -1);
  }
  for (size_t i = 0; i < sizeof(options)/sizeof(options[0]); ++i) {
    int param = !strcmp(options[i], "param");
    lua_getglobal(L, "collectgarbage"); lua_pushstring(L, options[i]);
    if (param) { lua_pushliteral(L, "pause"); lua_pushinteger(L, 999); }
    assert(lua_pcall(L, param ? 3 : 1, 1, 0) == LUA_OK);
    if (param) integer(L, -1, -1);
    else assert(lua_isnil(L, -1));
    lua_pop(L, 1);
  }
  return 0;
}

static void finalizer(lua_State *L) {
  lua_newtable(L); lua_newtable(L);
  lua_pushcfunction(L, blocked); lua_setfield(L, -2, "__gc");
  lua_setmetatable(L, -2); lua_pop(L, 1);
  lua_gc(L, LUA_GCCOLLECT);
  assert(finalized == 1 && lua_gc(L, LUA_GCISRUNNING));
  defaults(L);
}

int main(void) {
  Ledger mem = {0};
  lua_State *L = lua_newstate(tracked_alloc, &mem, 17);
  assert(L);
  c_params(L);
  mode_scope(L);
  luaL_openselectedlibs(L, LUA_GLIBK, 0);
  assert((size_t)lua_gc(L, LUA_GCCOUNT)*1024 + (size_t)lua_gc(L, LUA_GCCOUNTB) == mem.bytes);
  lua_options(L);
  lua_params(L);
  invalid(L);
  collector(L);
  finalizer(L);
  lua_close(L);
  assert(!mem.live && !mem.bytes);
  puts("GC modes, parameters, collection effects and blocked finalizer calls OK");
}
