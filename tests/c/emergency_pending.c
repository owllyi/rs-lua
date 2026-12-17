/* The first emergency puts an otherwise unreachable userdata in the
 * finalization queue. The second must retain it and the graph below it
 * even when no further object has registered a finalizer. */
#include "emergency_track.h"
#include "lauxlib.h"
#include <stdio.h>

typedef struct {
  Fault fault;  /* allocator user data */
  int held_released, finalized, budget;
} State;
static const char held[] = "reachable only through a pending userdata and its uservalue";
static const char pressure[481] = "retry a long string";

static State *state(lua_State *L) {
  void *ud;
  assert(lua_getallocf(L, &ud) == fault_alloc);
  return ud;
}

static void *release_held(void *ud, void *p, size_t old, size_t n) {
  State *s = ud;
  assert(p == held && old == sizeof held && !n);
  ++s->held_released;
  return NULL;
}

static void check_value(lua_State *L, int i) {
  assert(lua_type(L, i) == LUA_TUSERDATA && lua_rawlen(L, i) == 57);
  assert(((unsigned char *)lua_touserdata(L, i))[56] == 149);
  assert(lua_getiuservalue(L, i, 1) == LUA_TTABLE);
  assert(lua_rawgeti(L, -1, 1) == LUA_TSTRING && lua_tostring(L, -1) == held);
  lua_pop(L, 2);
}

static int finalize(lua_State *L) {
  State *s = state(L);
  assert(!s->held_released && !s->finalized);
  check_value(L, 1);
  ++s->finalized;
  return 0;
}

static void weak(lua_State *L, const char *mode) {
  lua_createtable(L, 2, 2);
  lua_newtable(L);
  lua_pushstring(L, mode); lua_setfield(L, -2, "__mode");
  lua_setmetatable(L, -2);
}

static void setup(lua_State *L, int mode) {
  assert(!lua_gc(L, LUA_GCSTOP));
  weak(L, "k");                       /* 1, key retained while pending */
  weak(L, "v");                       /* 2, value cleared before marking */
  memset(lua_newuserdatauv(L, 57, 1), 149, 57);  /* 3, the only finalizer */
  lua_newtable(L);
  lua_pushcfunction(L, finalize); lua_setfield(L, 4, "__gc");
  lua_setmetatable(L, 3);
  lua_createtable(L, 1, 0);
  lua_pushexternalstring(L, held, sizeof held - 1, release_held, state(L));
  lua_rawseti(L, 4, 1);
  assert(lua_setiuservalue(L, 3, 1));
  lua_pushvalue(L, 3); lua_pushinteger(L, 615); lua_rawset(L, 1);
  lua_pushvalue(L, 3); lua_rawseti(L, 2, 1);
  if (mode == LUA_GCGEN) assert(lua_gc(L, mode) == LUA_GCINC);
  else assert(!lua_gc(L, LUA_GCCOLLECT));
  lua_pop(L, 1);
}

static int request(lua_State *L) {
  State *s = state(L);
  arm(L, &s->fault, 1, s->budget);
  lua_pushlstring(L, pressure, sizeof pressure);
  s->fault.active = 0;
  return 1;
}

static void still_pending(lua_State *L) {
  State *s = state(L);
  assert(!s->held_released && !s->finalized && !lua_gc(L, LUA_GCISRUNNING));
  assert(lua_gettop(L) == 2);
  assert(lua_rawgeti(L, 2, 1) == LUA_TNIL); lua_pop(L, 1);
  lua_pushnil(L);
  assert(lua_next(L, 1) && lua_tointeger(L, -1) == 615);
  check_value(L, -2);
  lua_pop(L, 1);
  assert(!lua_next(L, 1) && lua_gettop(L) == 2);
}

static void scenario(int mode, int close_only) {
  State s = {0};
  lua_State *L = lua_newstate(fault_alloc, &s.fault, 91);
  assert(L);
  setup(L, mode);
  for (int i = 0; i < 3; ++i) {
    s.budget = i == 1 ? 2 : 1;
    lua_pushcfunction(L, request);
    int rc = lua_pcall(L, 0, 1, 0);
    s.fault.active = 0;
    assert(observed_retry(&s.fault));
    if (s.budget == 2) {
      assert(rc == LUA_ERRMEM && !strcmp(lua_tostring(L, -1), "not enough memory"));
    } else {
      assert(rc == LUA_OK && lua_rawlen(L, -1) == sizeof pressure);
    }
    lua_pop(L, 1);
    still_pending(L);
  }
  lua_pushlstring(L, pressure, sizeof pressure);
  lua_pop(L, 1);
  still_pending(L);
  if (!close_only) {
    assert(!lua_gc(L, LUA_GCCOLLECT));
    /* Its owner must survive the callback. Lua 5.5.1 may release it in
     * this collection (generational) or the next one (incremental). */
    assert(s.finalized == 1 && !lua_gc(L, LUA_GCISRUNNING));
    assert(!lua_gc(L, LUA_GCCOLLECT));
    assert(s.finalized == 1 && s.held_released == 1);
    lua_pushnil(L);
    assert(!lua_next(L, 1));
  }
  lua_close(L);
  assert(s.finalized == 1 && s.held_released == 1 && s.fault.discarded == 3);
  assert(!s.fault.ledger.live && !s.fault.ledger.bytes);
  printf("%s %s: 3 emergency collections, 1 finalizer, 1 retained owner released\n",
         mode == LUA_GCGEN ? "gen" : "inc", close_only ? "close" : "full");
}

int main(void) {
  for (int close_only = 0; close_only < 2; ++close_only) {
    scenario(LUA_GCINC, close_only);
    scenario(LUA_GCGEN, close_only);
  }
}
