/* Concatenation computes its final length during right-to-left conversion.
 * Deny each allocation and verify the bytes after a moving allocator retry. */
#include "emergency_track.h"
#include "lauxlib.h"
#include <stdio.h>

static int join(lua_State *L) {
  lua_concat(L, lua_gettop(L));
  return 1;
}

static size_t one(int gen, size_t at, int budget) {
  Fault fault = {0};
  lua_State *L = lua_newstate(fault_alloc, &fault, 41);
  assert(L);
  if (gen) lua_gc(L, LUA_GCGEN);
  lua_gc(L, LUA_GCSTOP);
  char data[96];
  memset(data, 'z', sizeof data);
  data[8] = 0;
  lua_pushcfunction(L, join);
  lua_pushlstring(L, data, sizeof data);
  lua_pushinteger(L, 419);
  lua_pushlstring(L, data, 31);
  lua_pushnumber(L, 3.5);
  lua_pushliteral(L, "abc");
  arm(L, &fault, at, budget);
  int status = lua_pcall(L, 5, 1, 0);
  fault.active = 0;
  assert(!budget || observed_retry(&fault));
  assert(lua_gettop(L) == 1);
  if (budget == 2) {
    assert(status == LUA_ERRMEM);
    assert(!strcmp(lua_tostring(L, -1), "not enough memory"));
  } else {
    size_t n;
    const char *s = lua_tolstring(L, -1, &n);
    assert(status == LUA_OK && n == 136);
    assert(!memcmp(s, data, 96) && !memcmp(s + 96, "419", 3));
    assert(!memcmp(s + 99, data, 31) && !memcmp(s + 130, "3.5abc", 6) && !s[n]);
  }
  lua_settop(L, 0);
  lua_pushliteral(L, "x");
  lua_pushliteral(L, "y");
  lua_concat(L, 2);
  assert(!strcmp(lua_tostring(L, -1), "xy"));
  lua_close(L);
  assert(fault.discarded == 1 && !fault.ledger.live && !fault.ledger.bytes);
  return fault.req.requests;
}

static void lengths(void) {
  Ledger ledger = {0};
  lua_State *L = lua_newstate(tracked_alloc, &ledger, 53);
  assert(L && lua_checkstack(L, 400));
  char src[96], out[300 * 96];
  for (size_t i = 0; i < sizeof src; ++i) src[i] = (char)(i % 13 ? i : 0);
  for (size_t n = 0; n <= 66; ++n) {
    for (size_t m = 0; m <= 66; ++m) {
      lua_pushlstring(L, src, n);
      lua_pushlstring(L, src, m);
      lua_concat(L, 2);
      size_t len;
      const char *s = lua_tolstring(L, -1, &len);
      assert(len == n + m && !memcmp(s, src, n) && !memcmp(s + n, src, m) && !s[len]);
      lua_pop(L, 1);
    }
    /* Keep the bounded test ledger below 512 live allocations. */
    lua_gc(L, LUA_GCCOLLECT);
  }
  size_t total = 0;
  for (int i = 0; i < 300; ++i) {
    size_t n = i % 91;
    lua_pushlstring(L, src, n);
    memcpy(out + total, src, n);
    total += n;
  }
  lua_concat(L, 300);
  assert(lua_rawlen(L, 1) == total && !memcmp(out, lua_tostring(L, 1), total));
  lua_close(L);
  assert(!ledger.live && !ledger.bytes);
}

/* A zero-operand concatenation does not pay a pending GC debt. The
 * positive case checks the collector even when no joining is required. */
static void empty(void) {
  Fault f = {0};
  lua_State *L = lua_newstate(fault_alloc, &f, 13);
  assert(L);
  lua_gc(L, LUA_GCGEN);
  lua_gc(L, LUA_GCSTOP);
  lua_pushexternalstring(L, discardable, sizeof discardable - 1, discard, &f);
  lua_pop(L, 1);
  lua_gc(L, LUA_GCRESTART);
  assert(f.discarded == 0);
  lua_concat(L, 0);
  assert(f.discarded == 0 && lua_gettop(L) == 1 && lua_rawlen(L, 1) == 0);
  lua_concat(L, 1);
  assert(f.discarded == 1 && lua_gettop(L) == 1);
  lua_close(L);
  assert(f.discarded == 1 && !f.ledger.live && !f.ledger.bytes);
}

static int pause_join(lua_State *L) {
  assert(lua_gettop(L) == 2);
  return lua_yield(L, 0);
}

/* luaV_finishOp continues an interrupted CONCAT without revisiting the
 * normal opcode's post-concat checkGC. Observe it with a pending debt. */
static void resumed(int prefix) {
  Fault f = {0};
  lua_State *L = lua_newstate(fault_alloc, &f, 47);
  assert(L);
  lua_State *T = lua_newthread(L);
  const char *src = prefix ? "local x=...; return 'v'..x..3"
                           : "local x=...; return x..3";
  assert(luaL_loadstring(T, src) == LUA_OK);
  lua_newtable(T);
  lua_newtable(T);
  lua_pushcfunction(T, pause_join);
  lua_setfield(T, -2, "__concat");
  lua_setmetatable(T, -2);
  int n = -1;
  assert(lua_resume(T, L, 1, &n) == LUA_YIELD && n == 0);
  assert(lua_checkstack(T, 512));
  lua_gc(L, LUA_GCGEN);
  lua_gc(L, LUA_GCSTOP);
  lua_pushexternalstring(L, discardable, sizeof discardable - 1, discard, &f);
  lua_pop(L, 1);
  lua_pushinteger(T, 42);
  lua_gc(L, LUA_GCRESTART);
  assert(!f.discarded);
  assert(lua_resume(T, L, 1, &n) == LUA_OK && n == 1);
  printf("resumed prefix %d released %d\n", prefix, f.discarded);
  assert(!f.discarded);
  if (prefix) assert(!strcmp(lua_tostring(T, -1), "v42"));
  else assert(lua_tointeger(T, -1) == 42);
  lua_concat(T, 1);
  assert(f.discarded == 1);
  lua_close(L);
  assert(f.discarded == 1 && !f.ledger.live && !f.ledger.bytes);
}

int main(void) {
  resumed(0);
  resumed(1);
  empty();
  lengths();
  for (int gen = 0; gen <= 1; ++gen) {
    size_t calls = one(gen, 0, 0);
    assert(calls > 0);
    for (size_t i = 1; i <= calls; ++i)
      for (int budget = 1; budget <= 2; ++budget)
        one(gen, i, budget);
    printf("concat %s %zu allocation retries and failures OK\n",
           gen ? "generational" : "incremental", calls);
  }
}
