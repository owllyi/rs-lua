/* Observe Lua 5.5.1 GC timing via the external-string release callback.
   Each case starts with a fresh generational collector. A pending step
   distinguishes a public operation from a similar sequence of raw pushes. */
#include "lauxlib.h"
#include "lualib.h"
#include <assert.h>
#include <stdio.h>

static const char bytes[] = "discardable external string used to observe a pending GC checkpoint";
static int released, observed, failures;

static void *release(void *ud, void *ptr, size_t old, size_t size) {
  (void)ud;
  assert(ptr == bytes && old == sizeof bytes && size == 0);
  ++released;
  return NULL;
}

static int observe(lua_State *L) {
  observed = released;
  lua_pushboolean(L, 1);
  return 1;
}

static int describe(lua_State *L) {
  observed = released;
  lua_pushvalue(L, lua_upvalueindex(1));
  return 1;
}

/* Slots 1..4 hold a string, a table with a metatable, and two plain
   tables. The last can also serve as the upvalue for luaL_setfuncs. */
static lua_State *start(void) {
  lua_State *L = luaL_newstate();
  assert(L);
  released = 0;
  observed = -1;
  lua_gc(L, LUA_GCGEN);
  lua_gc(L, LUA_GCSTOP);
  luaL_getsubtable(L, LUA_REGISTRYINDEX, LUA_LOADED_TABLE);
  lua_pop(L, 1);  /* avoid a table creation checkpoint in luaL_requiref */
  lua_pushliteral(L, "existing");
  lua_newtable(L);
  lua_newtable(L);
  lua_pushcfunction(L, observe);
  lua_setfield(L, -2, "probe");
  lua_pushvalue(L, 1);
  lua_pushcclosure(L, describe, 1);
  lua_setfield(L, -2, "__tostring");
  lua_setmetatable(L, -2);
  lua_newtable(L);
  lua_newtable(L);
  lua_pushexternalstring(L, bytes, sizeof bytes - 1, release, NULL);
  lua_pop(L, 1);
  lua_gc(L, LUA_GCRESTART);
  assert(!released);
  return L;
}

static void finish(lua_State *L, const char *name, int expected, int during) {
  printf("%s: released=%d observed=%d\n", name, released, observed);
  if (released != expected || observed != during) {
    fprintf(stderr, "%s: expected released=%d observed=%d\n", name, expected, during);
    ++failures;
  }
  lua_close(L);
  assert(released == 1);
}

static const char *reader(lua_State *L, void *ud, size_t *len) {
  if (observed < 0) {
    observed = released;
    *len = sizeof "return 42" - 1;
    return "return 42";
  }
  if (ud) lua_gc(L, LUA_GCRESTART);
  *len = 0;
  return NULL;
}

static void load(int late) {
  lua_State *L = start();
  if (late) lua_gc(L, LUA_GCSTOP);
  assert(lua_load(L, reader, late ? &late : NULL, "=probe", "t") == LUA_OK);
  assert(lua_isfunction(L, -1));
  finish(L, late ? "restart at EOF" : "restart before load", !late, !late);
}

/* The prefix and default message are public string pushes, even if
   there is no caller location or assert discards the default. */
static void base_error(const char *name, int check, int value, int flag, int gc) {
  lua_State *L = start();
  lua_gc(L, LUA_GCSTOP);
  luaL_requiref(L, "_G", luaopen_base, 1);
  lua_pop(L, 1);
  lua_getglobal(L, check ? "assert" : "error");
  if (check) lua_pushboolean(L, flag);
  lua_pushvalue(L, value);
  if (!check) lua_pushinteger(L, flag);
  lua_gc(L, LUA_GCRESTART);
  int ok = check && flag;
  assert(lua_pcall(L, 2, LUA_MULTRET, 0) == (ok ? LUA_OK : LUA_ERRRUN));
  assert(lua_gettop(L) == (ok ? 6 : 5) && lua_rawequal(L, value, -1));
  finish(L, name, gc, -1);
}

#define CHECK(op, expected, during) do { \
  lua_State *L = start(); \
  op; \
  finish(L, #op, expected, during); \
} while (0)

int main(void) {
  static const luaL_Reg funcs[] = {{"fn", observe}, {NULL, NULL}};
  static const luaL_Reg placeholders[] = {{"fn", NULL}, {NULL, NULL}};
  CHECK(lua_pushnil(L), 0, -1);
  CHECK(lua_pushstring(L, NULL), 1, -1);
  CHECK(lua_pushstring(L, "existing"), 1, -1);
  CHECK(luaL_tolstring(L, 1, NULL), 0, -1);
  CHECK(luaL_tolstring(L, 2, NULL), 1, 1);
  CHECK(luaL_getmetafield(L, 3, "missing"), 0, -1);
  CHECK(luaL_getmetafield(L, 2, "missing"), 1, -1);
  CHECK(luaL_getmetafield(L, 2, "probe"), 1, -1);
  CHECK(luaL_callmeta(L, 2, "probe"), 1, 1);
  CHECK(luaL_setfuncs(L, funcs, 0), 0, -1);
  CHECK(luaL_setfuncs(L, funcs, 1), 1, -1);
  CHECK(luaL_setfuncs(L, placeholders, 0), 0, -1);
  CHECK(luaL_setfuncs(L, placeholders, 1), 0, -1);
  CHECK(luaL_requiref(L, "example", observe, 0), 1, 1);
  base_error("error(string)", 0, 1, 1, 1);
  base_error("error(string, 0)", 0, 1, 0, 0);
  base_error("error(table)", 0, 2, 1, 0);
  base_error("assert(false, table)", 1, 2, 0, 1);
  base_error("assert(true, table)", 1, 2, 1, 0);
  load(0);
  load(1);
  return failures != 0;
}
