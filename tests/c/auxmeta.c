#define _POSIX_C_SOURCE 200809L
#include "alloc.h"
#include "lauxlib.h"
#include "lualib.h"
#include <stdio.h>
#include <unistd.h>

static int marker;

static int repr(lua_State *L) {
  size_t n;
  int top = lua_gettop(L);
  const char *s = luaL_tolstring(L, 1, &n);
  assert(lua_gettop(L) == top + 1 && lua_type(L, -1) == LUA_TSTRING);
  assert(s == lua_tostring(L, -1) && lua_rawlen(L, -1) == n);
  return 1;
}

static int fail(lua_State *L) {
  return lua_error(L);
}

static int relocate(lua_State *L) {
  assert(lua_checkstack(L, 4000));
  lua_gc(L, LUA_GCCOLLECT);
  return 0;
}

static int upvalue(lua_State *L) {
  const char *s = luaL_tolstring(L, lua_upvalueindex(1), NULL);
  assert(!strcmp(s, "99"));
  assert(lua_isinteger(L, lua_upvalueindex(1)));
  return 1;
}

static void check(lua_State *L, const char *s, size_t n) {
  int top = lua_gettop(L);
  int type = lua_type(L, -1);
  size_t result;
  const char *value = luaL_tolstring(L, -1, &result);
  assert(value && result == n && !memcmp(value, s, n));
  assert(lua_gettop(L) == top + 1 && lua_type(L, -2) == type);
  assert(value == lua_tostring(L, -1) && lua_rawlen(L, -1) == n);
  lua_pop(L, 2);
}

static void check_pointer(lua_State *L, const char *kind) {
  const void *p = lua_topointer(L, -1);
  char expected[128];
  int n = snprintf(expected, sizeof(expected), "%s: %p", kind, p);
  assert(n > 0 && (size_t)n < sizeof(expected));
  check(L, expected, (size_t)n);
}

static void run(lua_State *L, const char *src, int expected) {
  assert(luaL_loadbufferx(L, src, strlen(src), "=meta", "t") == LUA_OK);
  int status = lua_pcall(L, 0, 1, 0);
  assert(lua_isstring(L, -1));
  printf("%d|%s\n", status, lua_tostring(L, -1));
  fflush(stdout);
  assert(status == expected);
  lua_pop(L, 1);
}

static int method(lua_State *L) {
  assert(lua_gettop(L) == 1 && lua_istable(L, 1));
  assert(lua_checkstack(L, 4000));
  lua_gc(L,LUA_GCCOLLECT);
  lua_pushinteger(L, 123);
  return 1;
}

static void fields(lua_State *L) {
  const char *longkey = "__this_is_a_metafield_with_a_long_name_123456789";
  lua_newtable(L);
  assert(luaL_getmetafield(L, -1, "__name") == LUA_TNIL);
  assert(!luaL_callmeta(L, -1, "__name") && lua_gettop(L) == 1);
  lua_newtable(L);
  lua_pushboolean(L, 0);
  lua_setfield(L, -2, "flag");
  lua_pushcfunction(L, method);
  lua_setfield(L, -2, longkey);
  lua_pushstring(L, "Node");
  lua_setfield(L, -2, "__name");
  lua_setmetatable(L, -2);
  assert(luaL_getmetafield(L, -1, "flag") == LUA_TBOOLEAN);
  assert(!lua_toboolean(L, -1) && lua_gettop(L) == 2);
  lua_pop(L, 1);
  assert(!luaL_callmeta(L, 1, "__missing") && lua_gettop(L) == 1);
  assert(luaL_getmetafield(L, 1, longkey) == LUA_TFUNCTION);
  assert(lua_tocfunction(L, -1) == method);
  lua_pop(L, 1);
  assert(luaL_callmeta(L, -1, longkey));
  assert(lua_gettop(L) == 2 && lua_tointeger(L, 2) == 123);
  lua_pop(L, 1);
  check_pointer(L,"Node");
}

static void conversion(lua_State *L) {
  lua_pushnil(L); check(L, "nil", 3);
  lua_pushboolean(L, 0); check(L, "false", 5);
  lua_pushboolean(L, 1); check(L, "true", 4);
  lua_pushinteger(L, -23); check(L, "-23", 3);
  lua_pushnumber(L, 1.0); check(L, "1.0", 3);
  lua_pushnumber(L, 1.25); check(L, "1.25", 4);
  lua_pushlstring(L, "abc\0def", 7); check(L, "abc\0def", 7);
  lua_pushlightuserdata(L, &marker); check_pointer(L, "userdata");
  lua_pushlightuserdata(L, NULL); check_pointer(L, "userdata");
  lua_pushcfunction(L, repr); check_pointer(L, "function");
  lua_pushthread(L); check_pointer(L, "thread");
  lua_newthread(L); check_pointer(L, "thread");
  lua_newuserdatauv(L, 10, 2); check_pointer(L, "userdata");
  lua_newtable(L); check_pointer(L, "table");
  lua_pushinteger(L, 99);
  lua_pushcclosure(L, upvalue, 1);
  assert(lua_pcall(L, 0, 1, 0) == LUA_OK);
  check(L, "99", 2);
  fields(L);

  luaopen_debug(L);
  lua_setglobal(L, "debug");
  lua_register(L, "repr", repr);
  lua_register(L, "fail", fail);
  lua_register(L, "relocate", relocate);
  run(L,
      "local t=debug.setmetatable({v='ok'}, {__tostring=function(x)\n"
      " relocate(); return x.v..'!' end}); return repr(t)", LUA_OK);
  run(L,
      "local t=debug.setmetatable({}, {__tostring=function()return 42 end})\n"
      "return repr(t)", LUA_OK);
  run(L,
      "local t=debug.setmetatable({}, {__tostring=function()return false end})\n"
      "return repr(t)", LUA_ERRRUN);
  run(L,
      "local t=debug.setmetatable({}, {__tostring=function() fail('inside') end})\n"
      "return repr(t)", LUA_ERRRUN);
  run(L,
      "debug.setmetatable(0,{__tostring=function(n) return n+4 end})\n"
      "local value=repr(22);debug.setmetatable(0,nil);return value", LUA_OK);
  run(L, "return repr(123.0)", LUA_OK);
  assert(lua_gettop(L) == 0);
}

static void interactive(lua_State *L) {
  /* A private, finite stdin. The test never waits for a terminal. */
  FILE *input = tmpfile();
  assert(input);
  assert(fputs("answer=6*7\n"
               "fail('message')\n"
               "fail(debug.setmetatable({}, {__tostring=function() return 'custom' end}))\n"
               "local = bad\n"
               "cont\n"
               "answer=answer+1\n", input) >= 0);
  rewind(input);
  assert(dup2(fileno(input), STDIN_FILENO) == STDIN_FILENO);
  assert(fclose(input) == 0);
  clearerr(stdin);
  run(L, "debug.debug();return answer", LUA_OK);
  run(L, "debug.debug();return answer", LUA_OK);
  assert(lua_getglobal(L, "answer") == LUA_TNUMBER);
  assert(lua_tointeger(L, -1) == 43);
  lua_pop(L, 1);
}

int main(void) {
  Ledger a = {0};
  lua_State *L = lua_newstate(tracked_alloc, &a, 7);
  assert(L);
  conversion(L);
  interactive(L);
  lua_pushcfunction(L, repr);
  lua_newtable(L);
  a.fail_at = a.allocations + 1;
  int status = lua_pcall(L, 1, 1, 0);
  a.fail_at = 0;
  assert(status == LUA_ERRMEM);
  lua_pop(L, 1);
  run(L, "return repr('resumed')", LUA_OK);
  lua_close(L);
  assert(!a.live && !a.bytes);
  puts("auxmeta: values, custom names, methods, prompts and OOM OK");
  return 0;
}
