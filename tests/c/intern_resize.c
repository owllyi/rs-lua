/* The fixed lexer names and short-string bucket transitions are visible
 * to embedders that intern strings under a strict lua_Alloc budget. */
#include "alloc.h"
#include <stdio.h>

typedef struct {
  Ledger mem;
  unsigned grows, shrinks;
  int deny_shrink;
} State;

static void *allocator(void *ud, void *p, size_t old, size_t size) {
  State *s = ud;
  if (p && old >= 1024 && size == old*2) ++s->grows;
  if (p && size >= 1024 && old == size*2) {
    ++s->shrinks;
    if (s->deny_shrink) return NULL;
  }
  return tracked_alloc(&s->mem, p, old, size);
}

static void keywords(lua_State *L, State *s) {
  const char *words[] = {
    "_ENV", "and", "break", "do", "else", "elseif", "end", "false",
    "for", "function", "global", "goto", "if", "in", "local", "nil",
    "not", "or", "repeat", "return", "then", "true", "until", "while",
    "__index", "__gc", "__close", "not enough memory"
  };
  size_t start = s->mem.allocations;
  for (size_t i = 0; i < sizeof words / sizeof words[0]; ++i) {
    const char *key = lua_pushlstring(L, words[i], strlen(words[i]));
    assert(!strcmp(key, words[i]));
    lua_pop(L, 1);
    if (s->mem.allocations != start) fprintf(stderr, "new key: %s\n", words[i]);
    assert(s->mem.allocations == start);
  }
}

static void exercise(unsigned seed, int deny) {
  State s = {0};
  lua_State *L = lua_newstate(allocator, &s, seed);
  assert(L);
  lua_gc(L, LUA_GCSTOP);
  keywords(L, &s);
  lua_createtable(L, 320, 0);
  const char *keepers[8];
  for (int i = 0; i < 300; ++i) {
    char name[40];
    int len = snprintf(name, sizeof name, "bucket-%03d", i);
    const char *key = lua_pushlstring(L, name, len);
    if (i < 8) keepers[i] = key;
    lua_rawseti(L, 1, i+1);
  }
  assert(s.grows == 2);
  for (int i = 8; i < 300; ++i) {
    lua_pushnil(L);
    lua_rawseti(L, 1, i+1);
  }
  s.deny_shrink = deny;
  for (int step = 0; step < 4; ++step) {
    if (step == 1) s.deny_shrink = 0;
    lua_gc(L, LUA_GCCOLLECT);
    assert(s.shrinks);
    keywords(L, &s);
    size_t start = s.mem.allocations;
    for (int i = 0; i < 8; ++i) {
      char name[40];
      int len = snprintf(name, sizeof name, "bucket-%03d", i);
      assert(lua_pushlstring(L, name, len) == keepers[i]);
      lua_pop(L, 1);
    }
    assert(s.mem.allocations == start);
  }
  assert(s.shrinks >= (unsigned)(2 + deny));
  lua_close(L);
  assert(!s.mem.bytes && !s.mem.live);
}

int main(void) {
  for (unsigned seed = 1; seed <= 8; ++seed)
    for (int deny = 0; deny < 2; ++deny) exercise(seed, deny);
  puts("fixed strings, two moving grows, shrinking and rollback OK");
}
