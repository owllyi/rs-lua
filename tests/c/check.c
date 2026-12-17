#include "alloc.h"
#include "lauxlib.h"
#include <limits.h>
#include <math.h>
#include <stdarg.h>
#include <stdio.h>

static void bytes(lua_State *L, int index, const char *want, size_t size) {
  size_t n;
  assert(lua_type(L, index) == LUA_TSTRING);
  const char *s = lua_tolstring(L, index, &n);
  if (n != size || memcmp(s, want, size)) {
    fprintf(stderr, "slot %d: expected %zu bytes '%s', got %zu '%s'\n",
            index, size, want, n, s);
    abort();
  }
  assert(s[n] == 0);
}
#define STRING(L,i,literal) bytes((L), (i), (literal), sizeof(literal) - 1)

static const char *vf(lua_State *L, const char *fmt, ...) {
  va_list ap;
  va_start(ap, fmt);
  const char *s = lua_pushvfstring(L, fmt, ap);
  va_end(ap);
  return s;
}

static void formats(lua_State *L) {
  assert(lua_gettop(L) == 0);
  const char *v = lua_pushfstring(L, "%d %I %f %s %s %c %%", INT_MIN,
      (lua_Integer)LUA_MININTEGER, -0.0, "text", (char *)NULL, '!');
  assert(v == lua_tostring(L, -1));
  STRING(L, -1, "-2147483648 -9223372036854775808 -0.0 text (null) ! %");
  v = vf(L, "%s%c%c%U%U%U%U%U%U", "a\0b", 0, 255, 0ul, 0x80ul,
         0x20acul, 0x1f680ul, 0x200000ul, 0x7ffffffful);
  assert(v == lua_tostring(L, -1));
  STRING(L, -1, "a\0\xff\0\xc2\x80\xe2\x82\xac\xf0\x9f\x9a\x80"
                "\xf8\x88\x80\x80\x80\xfd\xbf\xbf\xbf\xbf\xbf");
  char want[128];
  int n = snprintf(want, sizeof(want), "%p, %p", (void *)L, (void *)NULL);
  lua_pushfstring(L, "%p, %p", (void *)L, (void *)NULL);
  bytes(L, -1, want, (size_t)n);
  vf(L, "%I/%f/%f/%f/%f/%f/%f/%f/%f/%f/%d",
     (lua_Integer)LUA_MAXINTEGER, 3.0, 0.125, 2.0, 4.5, 5.0, 6.0, 7.5, 8.0, 9.0, 10);
  STRING(L, -1, "9223372036854775807/3.0/0.125/2.0/4.5/5.0/6.0/7.5/8.0/9.0/10");
  char large[1025];
  memset(large, 'z', sizeof(large) - 1);
  large[sizeof(large) - 1] = 0;
  v = lua_pushfstring(L, "a%s%s%s%c", large, large, large, 0);
  assert(lua_gettop(L) == 5 && lua_rawlen(L, -1) == 3074);
  lua_gc(L, LUA_GCCOLLECT);
  assert(v == lua_tostring(L, -1) && v[0] == 'a' && v[3073] == 0);
  for (int i = 1; i <= 3072; ++i) assert(v[i] == 'z');
  lua_pushfstring(L, "unknown %q + %U", 0xd800ul);
  STRING(L, -1, "unknown %q + \xed\xa0\x80");
  lua_settop(L, 0);
}

static int bad_version(lua_State *L) {
  luaL_checkversion_(L, 504, LUAL_NUMSIZES);
  abort();
}
static int bad_size(lua_State *L) {
  luaL_checkversion_(L, 504, 0);
  abort();
}
static int bad_stack(lua_State *L) {
  luaL_checkstack(L, 1000001, lua_tostring(L, 1));
  abort();
}
static int report(lua_State *L) {
  return luaL_error(L, "bad %s (%I): %f%%", "value", (lua_Integer)42, 3.5);
}
static int locations(lua_State *L) {
  for (int i = 0; i < 3; ++i) luaL_where(L, i);
  luaL_where(L, 9999);
  return 4;
}
static void chunk(lua_State *L, const char *name, const char *src, int status) {
  assert(lua_gettop(L) == 0);
  assert(luaL_loadbuffer(L, src, strlen(src), name) == LUA_OK);
  int result = lua_pcall(L, 0, LUA_MULTRET, 0);
  if (result != status) {
    fprintf(stderr, "%s: expected %d, got %d\n", src, status, result);
    abort();
  }
}

static void failure(lua_State *L, const char *message) {
  assert(lua_gettop(L) == 1);
  bytes(L, 1, message, strlen(message));
  lua_pop(L, 1);
}

static void reports(lua_State *L) {
  luaL_checkversion(L);
  luaL_checkstack(L, 4096, "check");
  luaL_where(L, 0);
  STRING(L, -1, "");
  lua_pop(L, 1);
  lua_pushcfunction(L, bad_version);
  assert(lua_pcall(L, 0, 0, 0) == LUA_ERRRUN);
  failure(L, "version mismatch: app. needs 504.0, Lua core provides 505.0");
  lua_pushcfunction(L, bad_size);
  assert(lua_pcall(L, 0, 0, 0) == LUA_ERRRUN);
  failure(L, "core and library have incompatible numeric types");
  lua_pushcfunction(L, bad_stack);
  assert(lua_pcall(L, 0, 0, 0) == LUA_ERRRUN);
  failure(L, "stack overflow");
  lua_pushcfunction(L, bad_stack);
  lua_pushliteral(L, "custom");
  assert(lua_pcall(L, 1, 0, 0) == LUA_ERRRUN);
  failure(L, "stack overflow (custom)");
  lua_register(L, "locations", locations);
  chunk(L, "@demo.lua", "local function f()\n local a,b,c,d=locations()\n"
        " return a,b,c,d\nend\nlocal a,b,c,d=f()\nreturn a,b,c,d", LUA_OK);
  assert(lua_gettop(L) == 4);
  STRING(L, 1, "");
  STRING(L, 2, "demo.lua:2: ");
  STRING(L, 3, "demo.lua:5: ");
  STRING(L, 4, "");
  lua_settop(L, 0);
  lua_register(L, "report", report);
  chunk(L, "=test", "\nreport()", LUA_ERRRUN);
  failure(L, "test:2: bad value (42): 3.5%");
  chunk(L, "first line\nsecond line", "\n\nreport()", LUA_ERRRUN);
  failure(L, "[string \"first line...\"]:3: bad value (42): 3.5%");
}

static const char *const choices[] = {"red", "blue", "42", "blue", NULL};

static int upvalue(lua_State *L) {
  int slot = lua_upvalueindex(1);
  luaL_checkany(L, slot);
  if (lua_type(L, slot) == LUA_TNUMBER) {
    luaL_checktype(L, slot, LUA_TNUMBER);
    assert(luaL_checkinteger(L, slot) == 42);
  }
  size_t n = 0;
  const char *value = luaL_checklstring(L, slot, &n);
  lua_gc(L, LUA_GCCOLLECT);
  luaL_checktype(L, slot, LUA_TSTRING);
  assert(n == 2 && !strcmp(value, "42"));
  assert(luaL_checkoption(L, slot, NULL, choices) == 2);
  assert(luaL_optinteger(L, lua_upvalueindex(2), 77) == 77);
  return 0;
}

static void conversions(lua_State *L) {
  const char def[] = "fallback\0ignored";
  size_t n;
  luaL_checktype(L, LUA_REGISTRYINDEX, LUA_TTABLE);
  lua_pushnil(L);
  luaL_checkany(L, 1);
  luaL_checktype(L, -1, LUA_TNIL);
  for (int i = 1; i <= 2; ++i) {  /* both explicit nil and missing */
    assert(luaL_optinteger(L, i, LUA_MININTEGER) == LUA_MININTEGER);
    assert(signbit(luaL_optnumber(L, i, -0.0)));
    assert(luaL_optlstring(L, i, def, &n) == def && n == 8);
    assert(luaL_optlstring(L, i, NULL, &n) == NULL && n == 0);
    assert(luaL_optstring(L, i, def) == def);
    assert(luaL_checkoption(L, i, "blue", choices) == 1);
  }
  assert(lua_gettop(L) == 1);
  lua_pushliteral(L, " +0x2a ");
  assert(luaL_checkinteger(L, 2) == 42 && luaL_checknumber(L, -1) == 42);
  luaL_checktype(L, 2, LUA_TSTRING);
  lua_pushliteral(L, " -0x1.8p+3 ");
  assert(luaL_optinteger(L, 3, 3) == -12 && luaL_optnumber(L, 3, 3) == -12);
  lua_pushnumber(L, -0.25);
  assert(luaL_checknumber(L, 4) == -0.25);
  assert(!strcmp(luaL_optstring(L, -1, def), "-0.25"));
  luaL_checktype(L, 4, LUA_TSTRING);
  lua_pushinteger(L, LUA_MAXINTEGER);
  assert(luaL_checkinteger(L, 5) == LUA_MAXINTEGER);
  assert(!strcmp(luaL_checkstring(L, 5), "9223372036854775807"));
  luaL_checktype(L, 5, LUA_TSTRING);
  lua_pushlstring(L, "blue\0tail", 9);
  const char *s = luaL_checklstring(L, -1, &n);
  assert(n == 9 && !memcmp(s, "blue\0tail", n));
  assert(luaL_checkoption(L, -1, NULL, choices) == 1);
  lua_pushinteger(L, 42);
  assert(luaL_checkoption(L, -1, NULL, choices) == 2);
  luaL_checktype(L, -1, LUA_TSTRING);
  assert(lua_gettop(L) == 7);
  lua_settop(L, 0);
  lua_pushinteger(L, 42);
  lua_pushcclosure(L, upvalue, 1);
  lua_pushvalue(L, 1);
  lua_call(L, 0, 0);
  lua_gc(L, LUA_GCCOLLECT);
  lua_call(L, 0, 0);
  assert(lua_gettop(L) == 0);
}

static int need_integer(lua_State *L) {
  luaL_checkinteger(L, 1);
  return 0;
}
static int need_number(lua_State *L) {
  luaL_optnumber(L, 1, 2.5);
  return 0;
}
static int need_string(lua_State *L) {
  luaL_checkstring(L, 1);
  return 0;
}
static int need_any(lua_State *L) {
  luaL_checkany(L, 2);
  return 0;
}
static int need_type(lua_State *L) {
  luaL_checktype(L, 1, LUA_TNUMBER);
  return 0;
}
static int need_option(lua_State *L) {
  luaL_checkoption(L, 1, NULL, choices);
  return 0;
}
static int opt_integer(lua_State *L) {
  luaL_optinteger(L, 1, 17);
  return 0;
}
static int opt_string(lua_State *L) {
  luaL_optstring(L, 1, "default");
  return 0;
}
static int opt_choice(lua_State *L) {
  luaL_checkoption(L, 1, "unknown", choices);
  return 0;
}
static int last(lua_State *L) {
  return luaL_argerror(L, -1, "last");
}
static int check_second(lua_State *L) {
  luaL_argcheck(L, 0, 2, "bad data");
  return 0;
}
static int expected(lua_State *L) {
  luaL_argexpected(L, 0, 1, "handle");
  return 0;
}
static int setmt(lua_State *L) {
  lua_setmetatable(L, 1);
  return 1;
}

static void diagnostics(lua_State *L) {
  lua_register(L, "int", need_integer);
  lua_register(L, "num", need_number);
  lua_register(L, "str", need_string);
  lua_register(L, "any", need_any);
  lua_register(L, "strict", need_type);
  lua_register(L, "choice", need_option);
  lua_register(L, "second", check_second);
  lua_register(L, "want", expected);
  lua_register(L, "optint", opt_integer);
  lua_register(L, "optstr", opt_string);
  lua_register(L, "optchoice", opt_choice);
  lua_register(L, "last", last);
  lua_register(L, "setmt", setmt);
  lua_pushlightuserdata(L, (void *)L);
  lua_setglobal(L, "pointer");
  const struct { const char *source, *message; } cases[] = {
    {"int()", "bad argument #1 to 'int' (number expected, got no value)"},
    {"int(nil)", "bad argument #1 to 'int' (number expected, got nil)"},
    {"int(false)", "bad argument #1 to 'int' (number expected, got boolean)"},
    {"int('4.5')", "bad argument #1 to 'int' (number has no integer representation)"},
    {"int(1/0)", "bad argument #1 to 'int' (number has no integer representation)"},
    {"int(0/0)", "bad argument #1 to 'int' (number has no integer representation)"},
    {"int(2^63)", "bad argument #1 to 'int' (number has no integer representation)"},
    {"num('2\\0')", "bad argument #1 to 'num' (number expected, got string)"},
    {"optint(false)", "bad argument #1 to 'optint' (number expected, got boolean)"},
    {"optstr(false)", "bad argument #1 to 'optstr' (string expected, got boolean)"},
    {"optchoice()", "bad argument #1 to 'optchoice' (invalid option 'unknown')"},
    {"last(true)", "bad extra argument #-1 to 'last' (last)"},
    {"str({})", "bad argument #1 to 'str' (string expected, got table)"},
    {"strict('42')", "bad argument #1 to 'strict' (number expected, got string)"},
    {"any(nil)", "bad argument #2 to 'any' (value expected)"},
    {"choice()", "bad argument #1 to 'choice' (string expected, got no value)"},
    {"choice('RED')", "bad argument #1 to 'choice' (invalid option 'RED')"},
    {"choice('no\\0yes')", "bad argument #1 to 'choice' (invalid option 'no')"},
    {"choice(14)", "bad argument #1 to 'choice' (invalid option '14')"},
    {"want(pointer)", "bad argument #1 to 'want' (handle expected, got light userdata)"},
    {"want(setmt({},{__name='Widget\\255\\0type'}))",
     "bad argument #1 to 'want' (handle expected, got Widget\xff)"},
    {"want(setmt({},{__name=22}))", "bad argument #1 to 'want' (handle expected, got table)"},
    {"want(setmt({},setmt({},{__index={__name='ignored'}})))",
     "bad argument #1 to 'want' (handle expected, got table)"},
    {"local fn=int; fn({})", "bad argument #1 to 'fn' (number expected, got table)"},
    {"local t={f=int}; t:f()", "calling 'f' on bad self (number expected, got table)"},
    {"local t={f=second}; t:f(0)", "bad argument #1 to 'f' (bad data)"},
    {"local obj=setmt({},{__call=int}); obj()", "bad extra argument #1 to 'obj' (number expected, got table)"},
    {"local obj=setmt({},{__call=second}); obj(0)", "bad argument #1 to 'obj' (bad data)"},
    {"local obj=setmt({},{__call=setmt({},{__call=second})}); obj()", "bad extra argument #2 to 'obj' (bad data)"},
    {"local t={m=setmt({},{__call=second})}; t:m()", "calling 'm' on bad self (bad data)"},
  };
  for (size_t i = 0; i < sizeof(cases)/sizeof(cases[0]); ++i) {
    char message[256];
    int n = snprintf(message, sizeof(message), "check.lua:1: %s", cases[i].message);
    assert(n > 0 && (size_t)n < sizeof(message));
    chunk(L, "@check.lua", cases[i].source, LUA_ERRRUN);
    failure(L, message);
  }
}

static int loaded(lua_State *L) {
  STRING(L, 2, LUA_LOADED_TABLE);
  luaL_checkstack(L, 8192, NULL);
  lua_gc(L, LUA_GCCOLLECT);
  lua_newtable(L);
  lua_pushcfunction(L, check_second);
  lua_setfield(L, -2, "from_registry");
  return 1;
}
static int fail_lookup(lua_State *L) {
  return luaL_error(L, "registry lookup failed");
}
static void check_fallback(lua_State *L, const char *message) {
  lua_pushcfunction(L, check_second);
  assert(lua_pcall(L, 0, 0, 0) == LUA_ERRRUN);
  failure(L, message);
}
static void fallback_names(lua_State *L) {
  check_fallback(L, "bad argument #2 to '?' (bad data)");
  lua_newtable(L);
  lua_pushcfunction(L, check_second);
  lua_rawseti(L, -2, 1); /* skip non-string keys */
  lua_newtable(L);
  lua_pushcfunction(L, check_second);
  lua_setfield(L, -2, "entry");
  lua_setfield(L, -2, "module");
  lua_pushvalue(L, -1);
  lua_setfield(L, LUA_REGISTRYINDEX, LUA_LOADED_TABLE);
  lua_pop(L, 1);
  check_fallback(L, "bad argument #2 to 'module.entry' (bad data)");
  lua_getfield(L, LUA_REGISTRYINDEX, LUA_LOADED_TABLE);
  lua_getfield(L, -1, "module");
  lua_setfield(L, -2, LUA_GNAME);
  lua_pushnil(L);
  lua_setfield(L, -2, "module");
  lua_pop(L, 1);
  check_fallback(L, "bad argument #2 to 'entry' (bad data)");
  lua_pushnil(L);
  lua_setfield(L, LUA_REGISTRYINDEX, LUA_LOADED_TABLE);
  lua_newtable(L);
  lua_pushcfunction(L, loaded);
  lua_setfield(L, -2, "__index");
  lua_setmetatable(L, LUA_REGISTRYINDEX);
  check_fallback(L, "bad argument #2 to 'from_registry' (bad data)");
  lua_newtable(L);
  lua_pushcfunction(L, fail_lookup);
  lua_setfield(L, -2, "__index");
  lua_setmetatable(L, LUA_REGISTRYINDEX);
  check_fallback(L, "registry lookup failed");
  lua_pushnil(L);
  lua_setmetatable(L, LUA_REGISTRYINDEX);
}

static char long_message[1025];
static int allocating(lua_State *L) {
  lua_pushfstring(L, "%s%s", long_message, long_message);
  return 1;
}

static int long_type(lua_State *L) {
  return luaL_typeerror(L, 1, long_message);
}
static void memory_errors(void) {
  memset(long_message, 'x', sizeof(long_message) - 1);
  Ledger m = {0};
  lua_State *L = lua_newstate(tracked_alloc, &m, 1);
  assert(L);
  lua_pushinteger(L, 42);
  m.fail_at = m.allocations + 1;
  /* The 5.5.1 release returns NULL without throwing or advancing the top. */
  assert(vf(L, "%s", long_message) == NULL);
  m.fail_at = 0;
  assert(lua_gettop(L) == 1 && lua_tointeger(L, 1) == 42);
  lua_pop(L, 1);
  /* Warm the call frame, then fail the temporary and final allocations. */
  lua_pushcfunction(L, allocating);
  assert(lua_pcall(L, 0, 1, 0) == LUA_OK);
  lua_pop(L, 1);
  for (size_t n = 1; n <= 3; ++n) {
    lua_pushcfunction(L, allocating);
    m.fail_at = m.allocations + n;
    int status = lua_pcall(L, 0, 1, 0);
    m.fail_at = 0;
    assert(status == LUA_ERRMEM);
    failure(L, "not enough memory");
    lua_pushcfunction(L, allocating);
    assert(lua_pcall(L, 0, 1, 0) == LUA_OK && lua_rawlen(L, -1) == 2048);
    lua_pop(L, 1);
    lua_gc(L, LUA_GCCOLLECT);
  }
  /* Conversion, type formatting and invalid-option formatting must unwind
   * through the same C boundary as lua_pushfstring on allocation failure. */
  const lua_CFunction checks[] = {need_string, long_type, need_option};
  for (size_t i = 0; i < sizeof(checks)/sizeof(checks[0]); ++i) {
    lua_pushcfunction(L, checks[i]);
    if (checks[i] == need_option) lua_pushstring(L, long_message);
    else lua_pushinteger(L, (lua_Integer)-9012995310705341LL);
    m.fail_at = m.allocations + 1;
    int status = lua_pcall(L, 1, 0, 0);
    m.fail_at = 0;
    assert(status == LUA_ERRMEM);
    failure(L, "not enough memory");
    lua_gc(L, LUA_GCCOLLECT);
  }
  lua_pushcfunction(L, long_type);
  lua_pushnil(L);
  assert(lua_pcall(L, 1, 0, 0) == LUA_ERRRUN);
  char message[1200];
  int n = snprintf(message, sizeof(message),
                   "bad argument #1 to '?' (%s expected, got nil)", long_message);
  assert(n > 0 && (size_t)n < sizeof(message));
  failure(L, message);
  lua_close(L);
  assert(m.live == 0 && m.bytes == 0);
}

int main(void) {
  lua_State *L = luaL_newstate();
  assert(L);
  formats(L);
  reports(L);
  conversions(L);
  diagnostics(L);
  fallback_names(L);
  lua_close(L);
  memory_errors();
  puts("auxiliary formats, stack, ABI, argument checks, diagnostics and allocation failures OK");
  return 0;
}
