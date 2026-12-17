/* Exercise string storage using the public API and a moving allocator.
 * The only executed chunk is the constant return statement below. */
#include "alloc.h"
#include "lauxlib.h"
#include <stdint.h>
#include <stdio.h>

#define LONG "0123456789012345678901234567890123456789X"
static const char source[] = "return 'X', 'Y', '" LONG "'";
static const char embedded[] = "x\0" LONG;
typedef struct {
  _Alignas(uint32_t) char bytes[1024];
  size_t n;
} Chunk;

typedef struct {
  Ledger ledger;
  int record, failed, budget, released;
  size_t requests[8], n, total;
} Trial;

static int writer(lua_State *L, const void *p, size_t n, void *ud) {
  (void)L;
  Chunk *d = ud;
  assert(n <= sizeof d->bytes - d->n);
  if (n) memcpy(d->bytes + d->n, p, n);
  d->n += n;
  return 0;
}

static void *allocate(void *ud, void *p, size_t old, size_t n) {
  Trial *t = ud;
  if (t->record && !p && old == LUA_TSTRING && n) {
    assert(t->n < sizeof t->requests / sizeof *t->requests);
    t->requests[t->n++] = n;
    t->total += n;
    if (t->failed < t->budget) {
      ++t->failed;
      return NULL;
    }
  }
  return tracked_alloc(&t->ledger, p, old, n);
}

static void *release(void *ud, void *p, size_t old, size_t n) {
  Trial *t = ud;
  assert(p == embedded && old == sizeof embedded && !n);
  assert(++t->released == 1);
  return NULL;
}

static int acquire(lua_State *L) {
  void *ud;
  assert(lua_getallocf(L, &ud) == allocate);
  Trial *t = ud;
  t->record = 1;
  const char *p = lua_pushexternalstring(L, embedded, sizeof embedded - 1, release, t);
  t->record = 0;
  assert(!t->released && p == embedded);
  return 1;
}

static void retries(int budget, int report) {
  Trial t = {.budget = budget};
  lua_State *L = lua_newstate(allocate, &t, 123);
  assert(L);
  lua_pushcfunction(L, acquire);
  int rc = lua_pcall(L, 0, 1, 0);
  t.record = 0;
  assert(t.failed == budget && t.n == (budget ? 2u : 1u));
  if (budget) assert(t.requests[0] == t.requests[1]);
  if (report && !budget) printf("owned external %zu\n", t.requests[0]);
  if (budget == 2) {
    assert(rc == LUA_ERRMEM && t.released == 1);
    assert(!strcmp(lua_tostring(L, 1), "not enough memory"));
  } else {
    assert(rc == LUA_OK && !t.released);
    lua_gc(L, LUA_GCCOLLECT);
    assert(lua_tostring(L, 1) == embedded && !t.released);
  }
  lua_pop(L, 1);
  lua_gc(L, LUA_GCCOLLECT);
  assert(t.released == 1);
  lua_close(L);
  assert(!t.ledger.live && !t.ledger.bytes && t.released == 1);
}

/* Hashing must agree across external and regular keys, even for external
 * strings whose length would get an internal copy interned. */
static void keys(lua_State *L, const char *s, size_t n) {
  lua_newtable(L);
  int table = lua_gettop(L);
  const char *copy = lua_pushlstring(L, s, n);
  assert(copy != s && !memcmp(copy, s, n) && !copy[n]);
  assert(lua_pushexternalstring(L, s, n, NULL, NULL) == s);
  assert(lua_rawequal(L, -1, -2));
  for (int i = 0; i < 64; ++i) {
    lua_pushvalue(L, table + 1 + (i & 1));
    lua_pushinteger(L, 200 + i);
    lua_rawset(L, table);
    lua_gc(L, LUA_GCCOLLECT);
    lua_pushvalue(L, table + 2 - (i & 1));
    assert(lua_rawget(L, table) == LUA_TNUMBER);
    assert(lua_tointeger(L, -1) == 200 + i);
    lua_pop(L, 1);
  }
  lua_settop(L, table - 1);
}

/* Check all lengths around Lua 5.5.1's intern threshold. Keep the strings
 * rooted while filling and collecting other buckets, then test both reuse
 * and the trailing zero through the public API. */
static void inline_strings(int report) {
  Trial t = {0};
  lua_State *L = lua_newstate(allocate, &t, 345);
  assert(L && lua_checkstack(L, 48));
  char bytes[42];
  for (size_t i = 0; i < sizeof bytes; i++)
    bytes[i] = i % 5 ? (char)(0x80 + i) : 0;
  for (size_t n = 0; n <= sizeof bytes; n++) {
    t.n = 0;
    t.record = 1;
    const char *p = lua_pushlstring(L, bytes, n);
    t.record = 0;
    assert(p && !memcmp(p, bytes, n) && !p[n]);
    assert(t.n == 1 || (!n && !t.n));
    /* These are allocator requests for the default LP64 configuration,
     * not assumptions about the layout of a string's public data. */
    if (sizeof(void *) == 8 && t.n)
      assert(t.requests[0] == (n <= 40 ? 24u : 32u) + n + 1);
    if (report && t.n && (n <= 1 || n == 40 || n == 41))
      printf("inline %zu bytes %zu\n", n, t.requests[0]);
  }
  for (int pass = 0; pass < 4; pass++) {
    lua_createtable(L, 196, 0);
    for (int i = 1; i <= 196; i++) {
      lua_pushfstring(L, "other-%d-%d", pass, i);
      lua_rawseti(L, -2, i);
    }
    lua_pop(L, 1);
    lua_gc(L, LUA_GCCOLLECT);
    for (size_t n = 0; n <= sizeof bytes; n++) {
      int at = (int)n + 1;
      const char *original = lua_tostring(L, at);
      assert(lua_rawlen(L, at) == n && !memcmp(original, bytes, n) && !original[n]);
      t.n = 0;
      t.record = 1;
      const char *again = lua_pushlstring(L, bytes, n);
      t.record = 0;
      assert(lua_rawequal(L, at, -1) && (original == again) == (n <= 40));
      assert(t.n == (n > 40 ? 1u : 0u));
      lua_pop(L, 1);
    }
  }
  lua_close(L);
  assert(!t.ledger.live && !t.ledger.bytes);
}

static void load(const Chunk *d, const char *mode, int report) {
  Trial t = {0};
  lua_State *L = lua_newstate(allocate, &t, 73);
  assert(L);
  t.record = 1;
  assert(luaL_loadbufferx(L, d->bytes, d->n, "=literal", mode) == LUA_OK);
  t.record = 0;
  assert(t.n == 3 && t.requests[0] == t.requests[1]);
  if (report)
    printf("%s X %zu Y %zu long %zu total %zu\n", mode, t.requests[0],
           t.requests[1], t.requests[2], t.total);
  assert(lua_pcall(L, 0, 3, 0) == LUA_OK);
  lua_gc(L, LUA_GCCOLLECT);
  const char *a = lua_tostring(L, 1), *b = lua_tostring(L, 2);
  const char *p = lua_tostring(L, 3);
  assert(!strcmp(a, "X") && !strcmp(b, "Y") && !strcmp(p, LONG));
  assert(((uintptr_t)p - (uintptr_t)d->bytes < d->n) == (*mode == 'B'));
  assert(lua_pushlstring(L, "X", 1) == a && lua_pushlstring(L, "Y", 1) == b);
  keys(L, "", 0);
  keys(L, "X", 1);
  keys(L, "x\0y", 3);
  keys(L, "0123456789012345678901234567890123456789", 40);
  keys(L, p, sizeof LONG - 1);
  keys(L, embedded, sizeof embedded - 1);
  assert(lua_tostring(L, 3) == p);
  lua_close(L);
  assert(!t.ledger.live && !t.ledger.bytes);
}

int main(int argc, char **argv) {
  int report = argc > 1 && !strcmp(argv[1], "--sizes");
  lua_State *L = luaL_newstate();
  Chunk d = {0};
  assert(L && luaL_loadbufferx(L, source, sizeof source - 1, "=source", "t") == LUA_OK);
  assert(!lua_dump(L, writer, &d, 1));
  lua_close(L);
  inline_strings(report);
  load(&d, "B", report);
  load(&d, "b", report);
  for (int i = 0; i <= 2; ++i) retries(i, report);
  puts("string storage: borrowed, copied, owned, cross-storage keys and retries OK");
}
