/* Observable order of base-library writes and auxiliary error construction.
 * Both engines use the same public callbacks and a moving allocator. */
#include "emergency_track.h"
#include "lauxlib.h"
#include "lualib.h"
#include <stdio.h>

static const char *const names[] = {
  "assert", "collectgarbage", "dofile", "error", "getmetatable", "ipairs",
  "loadfile", "load", "next", "pairs", "pcall", "print", "warn", "rawequal",
  "rawlen", "rawget", "rawset", "select", "setmetatable", "tonumber",
  "tostring", "type", "xpcall", "_G", "_VERSION", "_G", "_VERSION"
};
static int observe(lua_State *L) {
  int *n = lua_touserdata(L, lua_upvalueindex(1));
  int i = (*n)++;
  assert((size_t)i < sizeof names / sizeof *names);
  assert(lua_gettop(L) == 3 && !strcmp(luaL_checkstring(L, 2), names[i]));
  if (i < 23) assert(lua_iscfunction(L, 3));
  else if (i < 25) assert(lua_isboolean(L, 3) && !lua_toboolean(L, 3));
  else if (i == 25) assert(lua_rawequal(L, 1, 3));
  else assert(!strcmp(luaL_checkstring(L, 3), LUA_VERSION));
  assert(lua_checkstack(L, 120 + i * 10));
  lua_gc(L, LUA_GCCOLLECT);
  return 0;  /* Keep the key absent so the replacement is observable. */
}

static void globals(void) {
  int n = 0;
  lua_State *L = luaL_newstate();
  assert(L);
  lua_pushglobaltable(L);
  lua_newtable(L);
  lua_pushlightuserdata(L, &n);
  lua_pushcclosure(L, observe, 1);
  lua_setfield(L, -2, "__newindex");
  lua_setmetatable(L, -2);
  lua_pushcfunction(L, luaopen_base);
  assert(lua_pcall(L, 0, 1, 0) == LUA_OK);
  assert(n == 27 && lua_rawequal(L, 1, 2));
  lua_close(L);
}

typedef struct { Fault f; size_t at; int denials; } Trial;
static int bad(lua_State *L) {
  void *ud;
  assert(lua_getallocf(L, &ud) == fault_alloc);
  Trial *t = ud;
  arm(L, &t->f, t->at, t->denials);
  return luaL_typeerror(L, 1, "number");
}
static void type_error(size_t at, int denials) {
  Trial t = {.at = at, .denials = denials};
  lua_State *L = lua_newstate(fault_alloc, &t, 127);
  assert(L);
  lua_gc(L, LUA_GCSTOP);
  lua_pushcfunction(L, bad);
  lua_setglobal(L, "bad");
  assert(luaL_loadbuffer(L, "bad({})", 7, "@edge.lua") == LUA_OK);
  int status = lua_pcall(L, 0, 0, 0);
  t.f.active = 0;
  assert(status != LUA_OK && lua_gettop(L) == 1 && lua_type(L, 1) == LUA_TSTRING);
  if (denials) assert(observed_retry(&t.f));
  if (denials < 2) {
    assert(status == LUA_ERRRUN);
    assert(!strcmp(lua_tostring(L, 1),
                   "edge.lua:1: bad argument #1 to 'bad' (number expected, got table)"));
  }
  else if (at == 3) {
    /* The non-throwing formatter left its two predecessors on the stack. */
    assert(status == LUA_ERRRUN);
    assert(!strcmp(lua_tostring(L, 1), "number expected, got tableedge.lua:1: "));
  }
  else {
    assert(status == LUA_ERRMEM && !strcmp(lua_tostring(L, 1), "not enough memory"));
  }
  lua_settop(L, 0);
  assert(luaL_dostring(L, "return 6 * 7") == LUA_OK && lua_tointeger(L, 1) == 42);
  lua_close(L);
  assert(!t.f.ledger.bytes && !t.f.ledger.live);
}

int main(void) {
  globals();
  type_error(0, 0);
  for (size_t i = 1; i <= 4; ++i) {
    type_error(i, 1);
    type_error(i, 2);
  }
  puts("base registration and error construction OK");
}
