/* Lua 5.5.1 public API composition, with only in-memory input. */
#include "alloc.h"
#include "lauxlib.h"
#include "lualib.h"
#include <stdio.h>

typedef struct {
  Ledger ledger;
  void *payload;
  int releases;
} Arena;
typedef struct { Arena *arena; int owner, calls; } Route;

enum { PAYLOAD = 197 };

static void *allocate(void *ud, void *p, size_t old, size_t n) {
  Route *r = ud;
  Arena *a = r->arena;
  ++r->calls;
  if (p && p == a->payload) {
    /* A later lua_setallocf changes ordinary allocations. An external
     * string retains the exact owner (including ud) used at its creation. */
    assert(r->owner && old == PAYLOAD + 1 && !n && !a->releases);
    a->payload = NULL;
    ++a->releases;
  }
  return tracked_alloc(&a->ledger, p, old, n);
}

static Route *route(lua_State *L) {
  void *ud;
  assert(lua_getallocf(L, &ud) == allocate);
  return ud;
}

static void text(lua_State *L, int i, const char *s) {
  assert(lua_type(L, i) == LUA_TSTRING);
  assert(lua_rawlen(L, i) == strlen(s) && !strcmp(lua_tostring(L, i), s));
}

static int pause_here(lua_State *L) {
  assert(lua_gettop(L) == 1 && lua_isfunction(L, 1));
  return lua_yield(L, 1);
}

/* Test a seed by consuming it. Its exact bits and uniqueness are unspecified.
 * Making it from a suspended thread must leave that state undisturbed. */
static void seed(lua_State *T) {
  int n = lua_gettop(T);
  Route *r = route(T);
  int calls = r->calls;
  unsigned value = luaL_makeseed(T);
  assert(lua_gettop(T) == n && lua_status(T) == LUA_YIELD);
  assert(route(T) == r && r->calls == calls);
  lua_State *other = lua_newstate(luaL_alloc, NULL, value);
  assert(other && lua_version(other) == LUA_VERSION_NUM);
  luaL_checkversion(other);
  assert(lua_getallocf(other, NULL) == luaL_alloc);
  lua_newtable(other);
  lua_pushinteger(other, 123);
  lua_setfield(other, 1, "independent");
  assert(lua_getfield(other, 1, "independent") == LUA_TNUMBER);
  assert(lua_tointeger(other, 2) == 123);
  lua_close(other);
}

static void captured(lua_State *L, Route *replacement) {
  Arena *a = replacement->arena;
  lua_pushcfunction(L, pause_here);
  lua_setglobal(L, "pause_here");
  assert(luaL_loadstring(L, "local x=-1; return function() return x end") == LUA_OK);
  assert(lua_pcall(L, 0, 1, 0) == LUA_OK);
  assert(lua_gc(L, LUA_GCGEN) == LUA_GCINC);
  lua_State *T = lua_newthread(L);
  static const char code[] =
      "local x=41\nlocal function read() return x end\npause_here(read)\nreturn x,read()";
  assert(luaL_loadbufferx(T, code, sizeof code - 1, "@capture.lua", "t") == LUA_OK);
  int count;
  assert(lua_resume(T, L, 0, &count) == LUA_YIELD && count == 1);
  seed(T);
  lua_xmove(T, L, 1);
  assert(lua_gettop(L) == 3 && lua_isfunction(L, 3));
  assert(lua_upvalueid(L, 1, 1) != lua_upvalueid(L, 3, 1));
  lua_upvaluejoin(L, 1, 1, 3, 1);
  assert(lua_upvalueid(L, 1, 1) == lua_upvalueid(L, 3, 1));
  /* The joined open cell must follow the suspended thread's moving stack. */
  assert(lua_checkstack(T, 2048));
  lua_Debug ar;
  assert(lua_getstack(T, 1, &ar));
  assert(!strcmp(lua_getlocal(T, &ar, 1), "x") && lua_tointeger(T, -1) == 41);
  lua_pop(T, 1);
  void *ud;
  lua_Alloc owner = lua_getallocf(T, &ud);
  char *p = owner(ud, NULL, 0, PAYLOAD + 1);
  assert(p);
  a->payload = p;
  memset(p, 'q', PAYLOAD);
  p[PAYLOAD] = 0;
  assert(lua_pushexternalstring(T, p, PAYLOAD, owner, ud) == p);
  assert(!strcmp(lua_setlocal(T, &ar, 1), "x"));
  lua_setallocf(T, allocate, replacement);
  assert(route(L) == replacement);
  lua_gc(L, LUA_GCCOLLECT);
  assert(!a->releases && lua_gettop(T) == 0);
  /* Read the joined cell through the actual debug library before returning. */
  assert(luaopen_debug(L) == 1 && lua_istable(L, 4));
  assert(lua_getfield(L, 4, "getupvalue") == LUA_TFUNCTION);
  lua_pushvalue(L, 1);
  lua_pushinteger(L, 1);
  assert(lua_pcall(L, 2, 2, 0) == LUA_OK);
  text(L, 5, "x");
  assert(lua_tostring(L, 6) == p);
  lua_settop(L, 2);  /* retain only the new owner and the thread */
  assert(lua_resume(T, L, 0, &count) == LUA_OK && count == 2);
  assert(lua_tostring(T, -1) == p && lua_tostring(T, -2) == p);
  assert(lua_closethread(T, L) == LUA_OK);
  lua_settop(L, 1);
  lua_gc(L, LUA_GCCOLLECT);
  assert(!a->releases);
  lua_pushvalue(L, 1);
  assert(lua_pcall(L, 0, 1, 0) == LUA_OK && lua_tostring(L, -1) == p);
  lua_pop(L, 1);
  lua_pushnil(L);
  assert(!strcmp(lua_setupvalue(L, 1, 1), "x"));
  lua_gc(L, LUA_GCCOLLECT);
  assert(a->releases == 1 && !a->payload && replacement->calls);
  lua_settop(L, 0);
}

static int repr(lua_State *L) {
  assert(lua_gettop(L) == 1 && lua_type(L, 1) == LUA_TUSERDATA);
  lua_pushinteger(L, 65537);
  return 1;
}

static int raise_object(lua_State *L) {
  assert(lua_gettop(L) == 1 && lua_type(L, 1) == LUA_TUSERDATA);
  return lua_error(L);
}

static int inspect(lua_State *L) {
  int number = lua_upvalueindex(1), numeric = lua_upvalueindex(2);
  int object = lua_upvalueindex(3);
  assert(!lua_gettop(L));
  assert(!strcmp(lua_typename(L, lua_type(L, object)), "userdata"));
  assert(lua_isnumber(L, numeric) && lua_type(L, numeric) == LUA_TSTRING);
  char out[LUA_N2SBUFFSZ];
  memset(out, 0x3f, sizeof out);
  assert(!lua_numbertocstring(L, numeric, out));
  for (size_t i = 0; i < sizeof out; ++i) assert(out[i] == 0x3f);
  assert(lua_numbertocstring(L, number, out) == sizeof "65537");
  assert(!strcmp(out, "65537") && lua_isinteger(L, number));
  assert(lua_stringtonumber(L, out) == sizeof "65537");
  assert(lua_rawequal(L, number, 1) && lua_gettop(L) == 1);
  lua_pop(L, 1);
  assert(luaL_getmetafield(L, object, "__fail") == LUA_TFUNCTION);
  assert(lua_tocfunction(L, 1) == raise_object);
  lua_pop(L, 1);
  size_t len;
  const char *value = luaL_tolstring(L, object, &len);
  assert(len == 5 && !strcmp(value, out));
  assert(lua_gettop(L) == 1 && lua_type(L, object) == LUA_TUSERDATA);
  lua_pop(L, 1);
  luaL_callmeta(L, object, "__fail");
  assert(0);
  return 0;
}

static int handled;
static int handle(lua_State *L) {
  ++handled;
  assert(lua_gettop(L) == 1 && lua_type(L, 1) == LUA_TUSERDATA);
  luaL_traceback(L, L, "caught", 0);
  assert(lua_gettop(L) == 2 && strstr(lua_tostring(L, 2), "caught\nstack traceback:"));
  lua_pop(L, 1);
  return 1;  /* the original error object */
}

static void conversion_error(lua_State *L) {
  lua_newuserdatauv(L, 9, 0);
  lua_createtable(L, 0, 2);
  lua_pushcfunction(L, repr);
  lua_setfield(L, 2, "__tostring");
  lua_pushcfunction(L, raise_object);
  lua_setfield(L, 2, "__fail");
  lua_setmetatable(L, 1);
  lua_pushcfunction(L, handle);
  lua_pushinteger(L, 65537);
  lua_pushliteral(L, "  +41  ");
  lua_pushvalue(L, 1);
  lua_pushcclosure(L, inspect, 3);
  assert(lua_pcall(L, 0, 0, 2) == LUA_ERRRUN);
  assert(handled == 1 && lua_gettop(L) == 3 && lua_rawequal(L, 1, 3));
  lua_settop(L, 0);
}

int main(void) {
  Arena a = {0};
  Route first = {&a, 1, 0}, second = {&a, 0, 0};
  lua_State *L = lua_newstate(allocate, &first, luaL_makeseed(NULL));
  assert(L);
  captured(L, &second);
  conversion_error(L);
  lua_close(L);
  assert(!a.ledger.live && !a.ledger.bytes && a.releases == 1);
  puts("seeds, allocator ownership, suspended upvalues and error identity OK");
}
