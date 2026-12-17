#include "alloc.h"
#include "lauxlib.h"
#include <stdio.h>

/* Keep three distinct tables rooted below every protected call. */
enum { X = 1, Y, Z, HANDLER, RESULT };
static int calls;

static void same(lua_State *L, int idx, const char *name) {
  assert(lua_getglobal(L, name) == LUA_TTABLE);
  assert(lua_rawequal(L, idx, -1));
  lua_pop(L, 1);
}

static int raise_error(lua_State *L) {
  assert(lua_gettop(L) == 1);
  return lua_error(L);
}

static int forward(lua_State *L) {
  assert(lua_gettop(L) == 1 && lua_checkstack(L, 1024));
  lua_pushcfunction(L, raise_error);
  lua_pushvalue(L, 1);
  lua_call(L, 1, 0);  /* the outer handler must run exactly once */
  assert(0);
  return 0;
}

static int ok(lua_State *L) {
  assert(lua_gettop(L) == 1);
  lua_pushinteger(L, 42);
  return 2;
}

static int transform(lua_State *L) {
  ++calls;
  assert(lua_gettop(L) == 1 && lua_checkstack(L, 4096));
  lua_gc(L, LUA_GCCOLLECT);
  assert(lua_rawequal(L, 1, lua_upvalueindex(1)));
  lua_pushvalue(L, lua_upvalueindex(2));
  lua_pushinteger(L, 99);
  return 2;  /* only the first result becomes the error object */
}

static void mapping(lua_State *L, int from, int to) {
  lua_pushvalue(L, from);
  lua_pushvalue(L, to);
  lua_pushcclosure(L, transform, 2);
}

static int string_error(lua_State *L) {
  ++calls;
  assert(lua_gettop(L) == 1 && lua_type(L, 1) == LUA_TSTRING);
  lua_getglobal(L, "y");
  return 1;
}

static int no_result(lua_State *L) {
  ++calls;
  assert(lua_gettop(L) == 1);
  return 0;
}

static void start(lua_State *L) {
  lua_settop(L, Z);
  same(L, X, "x"); same(L, Y, "y"); same(L, Z, "z");
  lua_gc(L, LUA_GCCOLLECT);
  calls = 0;
}

static void check(lua_State *L, int result, int count) {
  assert(calls == count && lua_gettop(L) == RESULT);
  assert(lua_isfunction(L, HANDLER) && lua_rawequal(L, RESULT, result));
}

static void simple(lua_State *L) {
  start(L);
  mapping(L, X, Y);
  lua_pushcfunction(L, ok); lua_pushvalue(L, X);
  assert(lua_pcall(L, 1, 3, HANDLER) == LUA_OK && calls == 0);
  assert(lua_gettop(L) == HANDLER + 3 && lua_rawequal(L, -3, X));
  assert(lua_tointeger(L, -2) == 42 && lua_isnil(L, -1));

  for (int i = 0; i < 3; ++i) {
    start(L);
    mapping(L, X, Y);
    if (i == 2)
      assert(luaL_loadstring(L, "local function f(v) raise(v) end; f(...)") == LUA_OK);
    else
      lua_pushcfunction(L, i == 0 ? raise_error : forward);
    lua_pushvalue(L, X);
    assert(lua_pcall(L, 1, i == 1 ? 0 : LUA_MULTRET, i == 0 ? HANDLER : -3) == LUA_ERRRUN);
    check(L, Y, 1);
  }

  start(L);
  assert(luaL_loadstring(L, "local e=...; if e==x then return y,z end") == LUA_OK);
  lua_pushcfunction(L, raise_error); lua_pushvalue(L, X);
  assert(lua_pcall(L, 1, 5, -3) == LUA_ERRRUN);
  check(L, Y, 0);  /* handler was Lua code */

  for (int i = 0; i < 2; ++i) {
    start(L);
    lua_pushcfunction(L, string_error);
    if (i == 0) lua_pushinteger(L, 7);  /* failure before entering the callee */
    else assert(luaL_loadstring(L, "return x + 1") == LUA_OK);
    assert(lua_pcall(L, 0, 1, -2) == LUA_ERRRUN);
    check(L, Y, 1);
  }
}

static void nil_errors(lua_State *L) {
  start(L);
  lua_pushnil(L); lua_pushvalue(L, Y); lua_pushcclosure(L, transform, 2);
  lua_pushcfunction(L, raise_error); lua_pushnil(L);
  assert(lua_pcall(L, 1, 0, HANDLER) == LUA_ERRRUN);
  check(L, Y, 1);  /* handler sees nil before Lua normalizes it */

  for (int i = 0; i < 3; ++i) {
    start(L);
    if (i == 0) lua_pushcfunction(L, no_result);
    if (i == 1) {
      lua_pushvalue(L, X); lua_pushnil(L); lua_pushcclosure(L, transform, 2);
    }
    lua_pushcfunction(L, raise_error);
    if (i == 2) lua_pushnil(L); else lua_pushvalue(L, X);
    assert(lua_pcall(L, 1, 1, i == 2 ? 0 : HANDLER) == LUA_ERRRUN);
    assert(calls == (i != 2) && lua_type(L, -1) == LUA_TSTRING);
    assert(!strcmp(lua_tostring(L, -1), "<no error object>"));
  }
}

/* The inner call first replaces x with y. A second, handler-free pcall
   must leave y unchanged. Re-throw after both calls to reach the outer map. */
static int nested(lua_State *L) {
  assert(lua_gettop(L) == 2);
  mapping(L, 1, 2);
  lua_pushcfunction(L, raise_error); lua_pushvalue(L, 1);
  assert(lua_pcall(L, 1, 0, -3) == LUA_ERRRUN);
  assert(calls == 1 && lua_gettop(L) == 4 && lua_rawequal(L, 4, 2));
  lua_pushcfunction(L, raise_error); lua_pushvalue(L, 4);
  assert(lua_pcall(L, 1, 0, 0) == LUA_ERRRUN);
  assert(calls == 1 && lua_gettop(L) == 5 && lua_rawequal(L, 5, 2));
  return lua_error(L);
}

/* Errors thrown by a message handler can reach that same handler again. */
static int retry(lua_State *L) {
  ++calls;
  assert(lua_gettop(L) == 1 && calls <= 2);
  if (calls == 1) {
    same(L, 1, "x");
    lua_pushcfunction(L, raise_error); lua_getglobal(L, "y");
    assert(lua_pcall(L, 1, 0, 0) == LUA_ERRRUN);
    assert(calls == 1);
    return lua_error(L);
  }
  same(L, 1, "y");
  lua_getglobal(L, "z");
  return 1;
}

static int recursive(lua_State *L) {
  ++calls;
  assert(calls < 300 && lua_gettop(L) == 1);
  return lua_error(L);
}

static void handlers(lua_State *L) {
  start(L);
  mapping(L, Y, Z);
  lua_pushcfunction(L, nested); lua_pushvalue(L, X); lua_pushvalue(L, Y);
  assert(lua_pcall(L, 2, 0, -4) == LUA_ERRRUN);
  check(L, Z, 2);

  start(L);
  lua_pushcfunction(L, retry);
  lua_pushcfunction(L, raise_error); lua_pushvalue(L, X);
  assert(lua_pcall(L, 1, 0, -3) == LUA_ERRRUN);
  check(L, Z, 2);

  start(L);
  lua_pushcfunction(L, recursive);
  lua_pushcfunction(L, raise_error); lua_pushvalue(L, X);
  assert(lua_pcall(L, 1, 0, HANDLER) == LUA_ERRERR);
  assert(calls > 1 && lua_gettop(L) == RESULT && lua_type(L, RESULT) == LUA_TSTRING);
  assert(!strcmp(lua_tostring(L, RESULT), "error in error handling"));
}

static int out_of_memory(lua_State *L) {
  void *ud = NULL;
  assert(lua_getallocf(L, &ud) == tracked_alloc && ud);
  Ledger *mem = ud;
  mem->fail_at = mem->allocations + 1;
  lua_newtable(L);
  assert(0 && "allocation should fail");
  return 0;
}

int main(void) {
  Ledger mem = {0};
  lua_State *L = lua_newstate(tracked_alloc, &mem, 83);
  assert(L);
  lua_register(L, "raise", raise_error);
  lua_newtable(L); lua_pushvalue(L, X); lua_setglobal(L, "x");
  lua_newtable(L); lua_pushvalue(L, Y); lua_setglobal(L, "y");
  lua_newtable(L); lua_pushvalue(L, Z); lua_setglobal(L, "z");
  simple(L);
  nil_errors(L);
  handlers(L);

  start(L);
  lua_pushcfunction(L, no_result);
  lua_pushcfunction(L, out_of_memory);
  assert(lua_pcall(L, 0, 1, HANDLER) == LUA_ERRMEM);
  mem.fail_at = 0;
  assert(calls == 0 && lua_gettop(L) == RESULT && lua_type(L, RESULT) == LUA_TSTRING);
  assert(!strcmp(lua_tostring(L, RESULT), "not enough memory"));

  start(L);
  lua_pushcfunction(L, raise_error); lua_pushvalue(L, X);
  assert(lua_pcall(L, 1, 0, 0) == LUA_ERRRUN);
  assert(calls == 0 && lua_rawequal(L, -1, X));
  lua_close(L);
  assert(!mem.live && !mem.bytes);
  puts("errfunc indices, transforms, nested handlers, nil, ERRERR and OOM bypass OK");
}
