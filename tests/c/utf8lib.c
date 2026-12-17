#include "alloc.h"
#include "lauxlib.h"
#include "lualib.h"
#include <stdio.h>

static void start(lua_State *L, const char *field) {
  lua_settop(L, 0);
  assert(lua_getglobal(L, LUA_UTF8LIBNAME) == LUA_TTABLE);
  assert(lua_getfield(L, -1, field) == LUA_TFUNCTION);
  lua_remove(L, 1);
}

static void results(lua_State *L, int n) {
  int status = lua_pcall(L, lua_gettop(L) - 1, LUA_MULTRET, 0);
  if (status) fprintf(stderr, "unexpected UTF-8 error: %s\n", lua_tostring(L, -1));
  assert(status == LUA_OK && lua_gettop(L) == n);
}

static void fails(lua_State *L, const char *message) {
  assert(lua_pcall(L, lua_gettop(L) - 1, LUA_MULTRET, 0) == LUA_ERRRUN);
  assert(lua_gettop(L) == 1 && lua_type(L, 1) == LUA_TSTRING);
  if (!strstr(lua_tostring(L, 1), message))
    fprintf(stderr, "expected '%s', got '%s'\n", message, lua_tostring(L, 1));
  assert(strstr(lua_tostring(L, 1), message));
}

static void number(lua_State *L, int index, lua_Integer expected) {
  assert(lua_isinteger(L, index) && lua_tointeger(L, index) == expected);
}

static void bytes(lua_State *L, int index, const char *expected, size_t n) {
  size_t actual;
  assert(lua_type(L, index) == LUA_TSTRING);
  const char *p = lua_tolstring(L, index, &actual);
  assert(n == actual && !memcmp(p, expected, n));
}

static void script(lua_State *L, const char *src) {
  lua_settop(L, 0);
  assert(luaL_loadstring(L, src) == LUA_OK);
}

#define CP(n, s) {n, s, sizeof(s) - 1}
static const struct { lua_Integer code; const char *s; size_t len; } samples[] = {
  CP(0, "\0"), CP(127, "\x7f"), CP(128, "\xc2\x80"), CP(0x7ff, "\xdf\xbf"),
  CP(0x800, "\xe0\xa0\x80"), CP(0xd7ff, "\xed\x9f\xbf"),
  CP(0xd800, "\xed\xa0\x80"), CP(0xdfff, "\xed\xbf\xbf"),
  CP(0xe000, "\xee\x80\x80"), CP(0xffff, "\xef\xbf\xbf"),
  CP(0x10000, "\xf0\x90\x80\x80"), CP(0x10ffff, "\xf4\x8f\xbf\xbf"),
  CP(0x110000, "\xf4\x90\x80\x80"), CP(0x1fffff, "\xf7\xbf\xbf\xbf"),
  CP(0x200000, "\xf8\x88\x80\x80\x80"), CP(0x3ffffff, "\xfb\xbf\xbf\xbf\xbf"),
  CP(0x4000000, "\xfc\x84\x80\x80\x80\x80"), CP(0x7fffffff, "\xfd\xbf\xbf\xbf\xbf\xbf")
};
enum { COUNT = sizeof(samples) / sizeof(samples[0]) };

static void check_samples(lua_State *L) {
  char text[6 * COUNT];
  size_t n = 0;
  lua_Integer total = 0, positions = 0;
  start(L, "char");
  assert(lua_checkstack(L, COUNT));
  for (int i = 0; i < COUNT; ++i) {
    lua_pushinteger(L, samples[i].code);
    total += samples[i].code;
    positions += (lua_Integer)n + 1;
    memcpy(text + n, samples[i].s, samples[i].len);
    n += samples[i].len;
  }
  results(L, 1);
  bytes(L, 1, text, n);
  lua_setglobal(L, "text");
  lua_gc(L, LUA_GCCOLLECT);

  script(L, "return utf8.codepoint(text, 1, -1, true)");
  results(L, COUNT);
  for (int i = 0; i < COUNT; ++i) number(L, i+1, samples[i].code);
  script(L, "local a,b = 0,0; for p,c in utf8.codes(text, 0) do "
            "a=a+p; b=b+c end; return a,b,utf8.len(text,nil,nil,true)");
  results(L, 3);
  number(L, 1, positions); number(L, 2, total); number(L, 3, COUNT);

  lua_Integer pos = 1;
  for (int i = 0; i < COUNT; ++i) {
    lua_Integer cp = samples[i].code;
    lua_Integer next = pos + (lua_Integer)samples[i].len;
    int strict = cp <= 0x10ffff && (cp < 0xd800 || cp > 0xdfff);
    start(L, "codepoint");
    lua_getglobal(L, "text"); lua_pushinteger(L, pos);
    if (strict) {
      results(L, 1); number(L, 1, cp);
    } else fails(L, "invalid UTF-8 code");
    start(L, "len");
    lua_getglobal(L, "text"); lua_pushinteger(L, pos); lua_pushinteger(L, pos);
    if (strict) {
      results(L, 1); number(L, 1, 1);
    } else {
      results(L, 2); assert(lua_isnil(L, 1)); number(L, 2, pos);
    }
    for (lua_Integer j = pos - 2; j < next; ++j) {
      start(L, "offset");
      lua_getglobal(L, "text");
      if (j == pos - 2) lua_pushinteger(L, i + 1);
      else if (j == pos - 1) lua_pushinteger(L, i - COUNT);
      else {
        lua_pushinteger(L, 0);
        lua_pushinteger(L, j - (lua_Integer)n - 1);
      }
      results(L, 2); number(L, 1, pos); number(L, 2, next - 1);
    }
    pos = next;
  }
  start(L, "offset");
  lua_getglobal(L, "text"); lua_pushinteger(L, COUNT + 1);
  results(L, 2); number(L, 1, pos); number(L, 2, pos);
}

static void invalid(lua_State *L) {
  static const char *bad[] = {
    "\x80", "\xbf", "\xc0\x80", "\xc1\xbf", "\xc2", "\xe0\x9f\xbf",
    "\xe2\x82", "\xf0\x8f\xbf\xbf", "\xf8\x87\xbf\xbf\xbf",
    "\xfc\x83\xbf\xbf\xbf\xbf", "\xfe", "\xff", "\xe0\xa0!"
  };
  for (size_t i = 0; i < sizeof(bad) / sizeof(bad[0]); ++i) {
    start(L, "len");
    lua_pushstring(L, bad[i]); lua_pushinteger(L, 1);
    lua_pushinteger(L, -1); lua_pushboolean(L, 1);
    results(L, 2); assert(lua_isnil(L, 1)); number(L, 2, 1);
    start(L, "codepoint");
    lua_pushstring(L, bad[i]); lua_pushinteger(L, 1);
    lua_pushinteger(L, 1); lua_pushboolean(L, 1);
    fails(L, "invalid UTF-8 code");
  }
  static const struct { const char *src, *message; } errors[] = {
    {"return utf8.codes('\\x80')", "invalid UTF-8 code"},
    {"for p in utf8.codes('a\\x80') do return p end", "invalid UTF-8 code"},
    {"for p in utf8.codes('\\u{d800}') do return p end", "invalid UTF-8 code"},
    {"for p in utf8.codes('\\xff',true) do return p end", "invalid UTF-8 code"},
    {"return utf8.offset('\\x80',-1)", "initial position is a continuation byte"},
    {"return utf8.offset('é',1,2)", "initial position is a continuation byte"},
    {"return utf8.offset('abc',1,5)", "position out of bounds"},
    {"return utf8.len('abc',0)", "initial position out of bounds"},
    {"return utf8.len('abc',1,4)", "final position out of bounds"},
    {"return utf8.codepoint('abc',4)", "out of bounds"},
    {"return utf8.codepoint('abc',-4)", "out of bounds"},
    {"return utf8.char(-1)", "value out of range"},
    {"return utf8.char(1,0x80000000)", "value out of range"},
    {"return utf8.char(1.5)", "number has no integer representation"},
    {"return utf8.char(false)", "number expected, got boolean"},
    {"return utf8.len()", "string expected, got no value"},
    {"return utf8.offset('')", "number expected, got no value"}
  };
  for (size_t i = 0; i < sizeof(errors) / sizeof(errors[0]); ++i) {
    script(L, errors[i].src); fails(L, errors[i].message);
  }
  start(L, "len");
  lua_newtable(L); lua_newtable(L); lua_pushliteral(L, "custom");
  lua_setfield(L, -2, "__name"); lua_setmetatable(L, -2);
  fails(L, "string expected, got custom");
  start(L, "char");
  lua_pushinteger(L, 1); lua_pushinteger(L, -1);
  fails(L, "bad argument #2");
}

static void edges(lua_State *L) {
  script(L, "return utf8.charpattern,utf8.char(),utf8.char('65',0,66.0),utf8.len(123)");
  results(L, 4);
  static const char pattern[] = "[\0-\x7f\xc2-\xfd][\x80-\xbf]*";
  bytes(L, 1, pattern, sizeof(pattern) - 1);
  bytes(L, 2, "", 0); bytes(L, 3, "A\0B", 3); number(L, 4, 3);
  script(L, "return utf8.codepoint('abc',4,3)"); results(L, 0);
  script(L, "return utf8.offset('\\xe0\\x9e',-1)"); results(L, 2);
  number(L, 1, 1); number(L, 2, 2);
  script(L, "return utf8.offset('',0)"); results(L, 2);
  number(L, 1, 1); number(L, 2, 1);
  script(L, "return utf8.offset('abc',5)"); results(L, 1); assert(lua_isnil(L, 1));
  script(L, "return utf8.offset('abc',-4)"); results(L, 1); assert(lua_isnil(L, 1));
  script(L, "return utf8.len('ok\\xff')"); results(L, 2);
  assert(lua_isnil(L, 1)); number(L, 2, 3);
  script(L, "local f,s,i = utf8.codes(123); return s,i,f(s,false)");
  results(L, 4); bytes(L, 1, "123", 3);
  number(L, 2, 0); number(L, 3, 1); number(L, 4, '1');
  script(L, "local f = utf8.codes(''); return f('abc',0x8000000000000000)");
  results(L, 0);
  start(L, "len"); lua_pushliteral(L, "abc");
  lua_pushinteger(L, 1); lua_pushinteger(L, LUA_MININTEGER);
  results(L, 1); number(L, 1, 0);
  start(L, "offset"); lua_pushliteral(L, "abc"); lua_pushinteger(L, LUA_MININTEGER);
  results(L, 1); assert(lua_isnil(L, 1));
}

/* Compare strict, lax and partial intervals on both sides of the bulk
 * validator threshold. Ignore an invalid byte outside the selected range,
 * then check that a bad suffix reports an absolute byte position. */
static void long_slices(lua_State *L) {
  char text[96];
  memset(text, 'a', sizeof text);
  text[0] = (char)0x80;
  for (int at = 27; at <= 36; ++at) {
    for (int j = 0; j < COUNT; ++j) {
      size_t n = samples[j].len;
      lua_Integer cp = samples[j].code;
      int strict = cp <= 0x10ffff && (cp < 0xd800 || cp > 0xdfff);
      memcpy(text + at, samples[j].s, n);
      for (int mode = 0; mode < 3; ++mode) {
        start(L, "len");
        lua_pushlstring(L, text, at + n);
        lua_pushinteger(L, 2);
        lua_pushinteger(L, mode == 2 ? at + 1 : -1);
        lua_pushboolean(L, mode == 1);
        if (strict || mode == 1) {
          results(L, 1);
          number(L, 1, at);
        } else {
          results(L, 2);
          assert(lua_isnil(L, 1)); number(L, 2, at + 1);
        }
      }
    }
    text[at] = 'a';
    lua_gc(L, LUA_GCCOLLECT);
  }
  static const char *const bad[] = {
    "\xc0\x80", "\xe0\x9f\xbf", "\xf0\x8f\xbf\xbf",
    "\xf0\x90\x80", "\xe3" "ab", "\x80", "\xff"
  };
  for (size_t i = 0; i < sizeof bad / sizeof bad[0]; ++i) {
    size_t n = strlen(bad[i]);
    memset(text, 'a', 64);
    memcpy(text + 64, bad[i], n);
    start(L, "len");
    lua_pushlstring(L, text, 64 + n);
    lua_pushinteger(L, 7);
    results(L, 2);
    assert(lua_isnil(L, 1)); number(L, 2, 65);
  }
}

/* Every eight-byte block cuts a different part of a continuation run.
 * Offset walks byte boundaries without requiring well-formed UTF-8. */
static void offset_spans(lua_State *L) {
  char data[80];
  memset(data, 0x80, sizeof data);
  for (int i = 7; i <= 70; i += 7) data[i] = (char)0xf8;
  data[35] = 0;  /* ASCII ends at its first byte, even before a stray tail */
  static const struct { lua_Integer step; int from, first, last; } cases[] = {
    {2, 8, 15, 21}, {5, 8, 36, 36}, {10, 8, 71, 80}, {11, 8, 81, 81},
    {12, 8, 0, 0}, {LUA_MAXINTEGER, 8, 0, 0}, {-9, 81, 15, 21},
    {-10, 81, 8, 14}, {-11, 81, -1, -1}, {LUA_MININTEGER, 81, 0, 0}
  };
  for (size_t i = 0; i < sizeof cases / sizeof *cases; ++i) {
    start(L, "offset");
    lua_pushlstring(L, data, sizeof data);
    lua_pushinteger(L, cases[i].step);
    lua_pushinteger(L, cases[i].from);
    if (cases[i].first < 0) fails(L, "initial position is a continuation byte");
    else if (!cases[i].first) {
      results(L, 1);
      assert(lua_isnil(L, 1));
    } else {
      results(L, 2);
      number(L, 1, cases[i].first);
      number(L, 2, cases[i].last);
    }
  }
}

static void pressure(lua_State *L, Ledger *mem) {
  char data[4096];
  memset(data, 'x', sizeof(data));
  for (int bad = 1; bad >= 0; --bad) {
    data[sizeof(data) - 1] = bad ? (char)0xff : 'x';
    start(L, "codepoint"); lua_pushlstring(L, data, sizeof(data));
    lua_pushinteger(L, 1); lua_pushinteger(L, -1);
    if (bad) fails(L, "invalid UTF-8 code");
    else {
      results(L, sizeof(data));
      for (int i = 1; i <= (int)sizeof(data); ++i) number(L, i, 'x');
    }
  }
  for (int fail = 1; fail >= 0; --fail) {
    start(L, "char");
    assert(lua_checkstack(L, sizeof(data)));
    for (size_t i = 0; i < sizeof(data); ++i) lua_pushinteger(L, 'x');
    if (fail) {
      mem->fail_at = mem->allocations + 1;
      int rc = lua_pcall(L, sizeof(data), 1, 0);
      mem->fail_at = 0;
      assert(rc == LUA_ERRMEM && lua_type(L, -1) == LUA_TSTRING);
    } else {
      results(L, 1); bytes(L, 1, data, sizeof(data));
    }
  }
}

static void diagnostics(lua_State *L) {
  /* The module can now be found in package.loaded. Resolve a caller's
   * local name or method first, then fall back to the registered name. */
  lua_settop(L, 0);
  luaL_openselectedlibs(L, LUA_GLIBK | LUA_LOADLIBK | LUA_UTF8LIBK, 0);
  static const char source[] =
    "local _, a = pcall(utf8.offset, 'x', 1, 3)\n"
    "local _, b = pcall(utf8.len, false)\n"
    "local _, c = pcall(utf8.codes, '\\128')\n"
    "local _, d = pcall(utf8.char, -1)\n"
    "local function badint() return utf8.char(0.5) end\n"
    "local function badself() return utf8:len() end\n"
    "local function badcode() return utf8.codepoint('\\255') end\n"
    "local _, e = pcall(badint)\n"
    "local _, f = pcall(badself)\n"
    "local _, g = pcall(badcode)\n"
    "return a,b,c,d,e,f,g";
  static const char *const expected[] = {
    "bad argument #3 to 'utf8.offset' (position out of bounds)",
    "bad argument #1 to 'utf8.len' (string expected, got boolean)",
    "bad argument #1 to 'utf8.codes' (invalid UTF-8 code)",
    "bad argument #1 to 'utf8.char' (value out of range)",
    "utf8-diag.lua:5: bad argument #1 to 'char' (number has no integer representation)",
    "utf8-diag.lua:6: calling 'len' on bad self (string expected, got table)",
    "utf8-diag.lua:7: invalid UTF-8 code"
  };
  assert(luaL_loadbufferx(L, source, sizeof source - 1, "@utf8-diag.lua", "t") == LUA_OK);
  results(L, 7);
  for (int i = 0; i < 7; ++i) bytes(L, i+1, expected[i], strlen(expected[i]));

  start(L, "char");
  assert(lua_checkstack(L, 33));
  for (int i = 0; i < 32; ++i) lua_pushinteger(L, 123);
  lua_pushinteger(L, -1);
  fails(L, "bad argument #33 to 'utf8.char' (value out of range)");
}

int main(void) {
  Ledger mem = {0};
  lua_State *L = lua_newstate(tracked_alloc, &mem, 42);
  assert(L && luaopen_utf8(L) == 1);
  lua_setglobal(L, LUA_UTF8LIBNAME);
  check_samples(L);
  invalid(L);
  edges(L);
  long_slices(L);
  offset_spans(L);
  pressure(L, &mem);
  diagnostics(L);
  lua_close(L);
  assert(!mem.live && !mem.bytes);
  puts("UTF-8 strict/lax, offset pairs, iterators, stack growth and OOM OK");
}
