/* Refuse each allocation in one promotion, including the result header.
 * The external Lua argument has exactly one root, above the box slot.
 * The independent release callback erases it as soon as GC lets it go. */
#include "emergency_track.h"
#include "lauxlib.h"
#include <stdio.h>
enum { INPUT = 2 * LUAL_BUFFERSIZE + 19, CAPACITY = INPUT + 2 };
typedef struct {
  Fault fault;
  size_t target;
  int budget, copied, reclaimed, created, released, reads, writes;
  unsigned char argument[INPUT + 1];
  void *payload;
} Probe;

static void *watch(void *ud, void *p, size_t old, size_t n) {
  Probe *s = ud;
  if (p && p == s->payload) {
    assert(old == CAPACITY && !n);
    s->payload = NULL;
    ++s->released;
  }
  void *result = fault_alloc(&s->fault, p, old, n);
  if (!p && !old && n == CAPACITY && result) {
    assert(!s->payload);
    s->payload = result;
    ++s->created;
  }
  return result;
}

static void *discard_argument(void *ud, void *p, size_t old, size_t n) {
  Probe *s = ud;
  assert(p == s->argument && old == sizeof s->argument && !n);
  assert(s->copied || !s->fault.active);
  memset(p, 0xcc, INPUT);
  ++s->reclaimed;
  return NULL;
}

static unsigned char byte_at(size_t i) { return (unsigned char)(i * 31 + 7); }

static int build(lua_State *L) {
  void *ud;
  assert(lua_getallocf(L, &ud) == watch);
  Probe *s = ud;
  luaL_Buffer b;
  luaL_buffinit(L, &b);
  luaL_addchar(&b, '/');
  s->copied = 0;
  for (size_t i = 0; i < INPUT; ++i) s->argument[i] = byte_at(i);
  lua_pushexternalstring(L, (const char *)s->argument, INPUT, discard_argument, s);
  arm(L, &s->fault, s->target, s->budget);
  luaL_addvalue(&b);
  assert(!s->reclaimed && lua_gettop(L) == 1);
  assert(b.size == CAPACITY && b.n == INPUT + 1 && b.b == s->payload);
  s->copied = 1;
  luaL_pushresult(&b);  /* exact capacity, no final raw resize */
  s->fault.active = 0;
  return 1;
}

static size_t attempt(lua_State *L, Probe *s) {
  lua_pushcfunction(L, build);
  int rc = lua_pcall(L, 0, 1, 0);
  s->fault.active = 0;
  Request *r = &s->fault.req;
  assert(lua_gettop(L) == 1 && lua_type(L, 1) == LUA_TSTRING);
  int raw = r->old == 0 && r->size == CAPACITY;
  if (s->budget) {
    if (raw) assert(r->denied == 1 && !r->retries);
    else assert(observed_retry(&s->fault));
  }
  if (raw || s->budget == 2) {
    assert(rc == LUA_ERRMEM && !strcmp(lua_tostring(L, 1), "not enough memory"));
    /* A rejected header releases the external block immediately. A later
     * failure entering __close can leave the dead string owning it until GC. */
    if (s->copied && r->old == LUA_TSTRING)
      assert(!s->payload && s->created == 1 && s->released == 1);
  } else {
    assert(!rc && s->payload && s->created == 1 && !s->released);
    size_t n;
    const unsigned char *p = (const unsigned char *)lua_tolstring(L, 1, &n);
    assert(p == s->payload && n == INPUT + 1 && p[0] == '/' && p[n] == 0);
    for (size_t i = 0; i < INPUT; ++i) assert(p[i + 1] == byte_at(i));
    lua_gc(L, LUA_GCCOLLECT);
    assert(!s->released);  /* the empty box no longer owns these bytes */
  }
  lua_pop(L, 1);
  lua_gc(L, LUA_GCCOLLECT);
  lua_gc(L, LUA_GCCOLLECT);
  assert(s->reclaimed == 1 && !s->payload && s->released == s->created);
  assert(s->fault.discarded == s->fault.prior + 1);
  return r->requests;
}

static size_t trial(int gen, int warm, size_t target, int budget) {
  Probe s = {.target = target, .budget = budget};
  lua_State *L = lua_newstate(watch, &s, 150);
  assert(L);
  if (warm) {
    luaL_Buffer b;
    luaL_buffinitsize(L, &b, INPUT + 121);
    lua_pop(L, 1);
  }
  lua_gc(L, LUA_GCSTOP);
  if (gen) assert(lua_gc(L, LUA_GCGEN) == LUA_GCINC);
  else lua_gc(L, LUA_GCCOLLECT);
  assert(lua_checkstack(L, 64));
  size_t requests = attempt(L, &s);
  s.budget = s.reclaimed = s.created = s.released = 0;
  attempt(L, &s); /* retry on the same state after collection */
  lua_close(L);
  assert(!s.fault.ledger.live && !s.fault.ledger.bytes);
  return requests;
}

/* Registry metamethods may resize the stack and collect while installing the
 * box metatable. They must see both methods already installed on publication. */
static int registry(lua_State *L) {
  void *ud;
  assert(lua_getallocf(L, &ud) == watch);
  Probe *s = ud;
  int n = lua_gettop(L);
  assert((n == 2 || n == 3) && lua_istable(L, 1));
  assert(lua_checkstack(L, n == 2 ? 4096 : 16384));
  lua_gc(L, LUA_GCCOLLECT);
  assert(!s->reclaimed && !strcmp(lua_tostring(L, 2), "_UBOX*"));
  if (n == 2) ++s->reads;
  else {
    ++s->writes;
    assert(lua_getfield(L, 3, "__close") == LUA_TFUNCTION);
    assert(lua_getfield(L, 3, "__gc") == LUA_TFUNCTION);
    assert(lua_rawequal(L, 4, 5));
    lua_pop(L, 2);
    lua_rawset(L, 1);
  }
  return 0;
}

static void reentry(void) {
  Probe s = {0};
  lua_State *L = lua_newstate(watch, &s, 150);
  assert(L);
  lua_createtable(L, 0, 2);
  lua_pushcfunction(L, registry);
  lua_setfield(L, -2, "__index");
  lua_pushcfunction(L, registry);
  lua_setfield(L, -2, "__newindex");
  lua_setmetatable(L, LUA_REGISTRYINDEX);
  lua_gc(L, LUA_GCSTOP);
  attempt(L, &s);
  assert(s.reads == 1 && s.writes == 1);
  lua_close(L);
  assert(!s.fault.ledger.live && !s.fault.ledger.bytes);
}

int main(void) {
  reentry();
  for (int gen = 0; gen <= 1; ++gen)
    for (int warm = 0; warm <= 1; ++warm) {
      size_t n = trial(gen, warm, 0, 0);
      assert(n >= 3 && n <= 32);
      for (size_t i = 1; i <= n; ++i) {
        trial(gen, warm, i, 1);
        trial(gen, warm, i, 2);
      }
    }
  puts("buffer promotion, live argument, retry and single transfer OK");
}
