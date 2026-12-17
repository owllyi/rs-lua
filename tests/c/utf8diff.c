/* Run once per engine, then diff the output. Include result arity, type,
 * exact string bytes (also for errors), and all 64 bits of integers. */
#include "lua.h"
#include "lauxlib.h"
#include "lualib.h"
#include <assert.h>
#include <inttypes.h>
#include <stdio.h>
#include <string.h>

static uint32_t state = 443215;
static uint64_t hash = UINT64_C(0xcbf29ce484222325);
static unsigned long calls;
static lua_CFunction iterators[2];

static uint32_t next_word(void) {
  state ^= state << 13;
  state ^= state >> 17;
  state ^= state << 5;
  return state;
}

static void feed(uint64_t word) {
  for (int i = 0; i < 8; ++i) {
    hash ^= word & 255;
    hash *= UINT64_C(1099511628211);
    word >>= 8;
  }
}

static void report(const char *group) {
  printf("%s %lu %016" PRIx64 "\n", group, calls, hash);
}

static void start(lua_State *L, const char *name) {
  lua_settop(L, 0);
  lua_getglobal(L, "utf8");
  lua_getfield(L, -1, name);
  lua_remove(L, 1);
}

static int check(lua_State *L) {
  int rc = lua_pcall(L, lua_gettop(L) - 1, LUA_MULTRET, 0);
  ++calls;
  feed(rc);
  feed(lua_gettop(L));
  for (int i = 1; i <= lua_gettop(L); ++i) {
    int type = lua_type(L, i);
    feed(type);
    if (type == LUA_TNUMBER) {
      assert(lua_isinteger(L, i));
      feed((uint64_t)lua_tointeger(L, i));
    } else if (type == LUA_TSTRING) {
      size_t len;
      const char *s = lua_tolstring(L, i, &len);
      feed(len);
      for (size_t j = 0; j < len; ++j) feed((unsigned char)s[j]);
    } else assert(type == LUA_TFUNCTION || type == LUA_TNIL);
  }
  return rc;
}

static void sample(lua_State *L, const char *s, int len) {
  for (int lax = 0; lax <= 1; ++lax) {
    for (int j = 0; j < 4; ++j) {
      lua_Integer first = j ? (lua_Integer)(next_word() % (2*len+5)) - len - 2 : 1;
      lua_Integer last = j ? (lua_Integer)(next_word() % (2*len+5)) - len - 2 : -1;
      for (int islen = 0; islen <= 1; ++islen) {
        start(L, islen ? "len" : "codepoint");
        lua_pushlstring(L, s, len);
        lua_pushinteger(L, first);
        lua_pushinteger(L, last);
        lua_pushboolean(L, lax);
        check(L);
      }
    }
    start(L, "codes");
    lua_pushlstring(L, s, len);
    lua_pushboolean(L, lax);
    check(L);
    /* Also invoke each iterator directly with arbitrary control indices. */
    for (int p = -1; p <= len + 1; ++p) {
      lua_settop(L, 0);
      lua_pushcfunction(L, iterators[lax]);
      lua_pushlstring(L, s, len);
      lua_pushinteger(L, p);
      check(L);
    }
  }
  for (int n = -2; n <= 2; ++n) {
    for (int p = -1; p <= len + 1; ++p) {
      start(L, "offset");
      lua_pushlstring(L, s, len);
      lua_pushinteger(L, n);
      lua_pushinteger(L, p);
      check(L);
    }
  }
}

static void edges(lua_State *L) {
  for (int i = 0; i < 2; ++i) {
    lua_Integer extreme = i ? LUA_MININTEGER : LUA_MAXINTEGER;
    start(L, "len");
    if (i) lua_pushnil(L);
    check(L);
    start(L, "char");
    lua_pushnumber(L, 0.2);
    check(L);
    start(L, "char");
    lua_pushinteger(L, 0);
    lua_pushlightuserdata(L, NULL);
    check(L);
    start(L, "offset");
    lua_pushinteger(L, -2);
    lua_pushinteger(L, extreme);
    check(L);
    start(L, "offset");
    lua_pushinteger(L, -2);
    lua_pushinteger(L, 1);
    lua_pushinteger(L, extreme);
    check(L);
    for (int k = 0; k < 3; ++k) {
      lua_settop(L, 0);
      lua_pushcfunction(L, iterators[i]);
      lua_pushliteral(L, "abc");
      if (k == 2) lua_pushboolean(L, 0);
      else lua_pushinteger(L, k ? LUA_MAXINTEGER : LUA_MININTEGER);
      check(L);
    }
  }
  static char bytes[1000001];
  start(L, "codepoint");
  lua_pushlstring(L, bytes, sizeof(bytes));
  lua_pushinteger(L, 1);
  lua_pushinteger(L, -1);
  check(L);
}

int main(void) {
  lua_State *L = luaL_newstate();
  assert(L);
  luaopen_utf8(L);
  lua_setglobal(L, "utf8");
  for (int lax = 0; lax <= 1; ++lax) {
    start(L, "codes");
    lua_pushliteral(L, "");
    lua_pushboolean(L, lax);
    assert(check(L) == LUA_OK);
    iterators[lax] = lua_tocfunction(L, 1);
    assert(iterators[lax]);
  }
  for (int i = 0; i < 256; ++i) {
    char bytes[7];
    bytes[0] = (char)i;
    for (int tail = 0; tail <= 1; ++tail) {
      memset(bytes + 1, tail ? 0x80 : 0xbf, 6);
      for (int n = 1; n <= 7; ++n) sample(L, bytes, n);
    }
  }
  report("headers");
  for (int i = 0; i < 10000; ++i) {
    char bytes[12];
    int n = (int)(next_word() % 12);
    for (int j = 0; j < n; ++j) bytes[j] = (char)next_word();
    sample(L, bytes, n);
  }
  report("random");
  for (int i = 0; i < 4000; ++i) {
    start(L, "char");
    for (int j = 0; j < 3; ++j) lua_pushinteger(L, next_word() & 0x7fffffff);
    assert(check(L) == LUA_OK);
    size_t len;
    const char *s = lua_tolstring(L, 1, &len);
    char bytes[18];
    assert(len <= sizeof(bytes));
    memcpy(bytes, s, len);  /* sample() pops the source string */
    sample(L, bytes, (int)len);
  }
  report("extended");
  for (int i = 0; i < 65536; ++i) {
    start(L, "char");
    lua_pushinteger(L, i);
    assert(check(L) == LUA_OK);
  }
  report("BMP");
  edges(L);
  report("edges");
  lua_close(L);
}
