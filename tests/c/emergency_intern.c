/* luaS_resize can keep its old buckets after two allocator failures. The
 * following string object is still mandatory. Find the bucket boundary
 * separately for each implementation and keep or drop the old strings. */
#include "emergency_track.h"
#include "lauxlib.h"
#include <stdio.h>

typedef enum { BYTES, CSTRING, LOOKUP, FIELD, EXTERNAL, INVALID, END } Op;
static const char *const names[END] = {"bytes", "cstring", "lookup", "field", "external", "invalid"};
static const char text[] = "fresh-boundary-key";
typedef struct {
  Fault fault;
  size_t at;
  int budget;
  Op op;
} State;

static lua_State *start(State *s, int gen) {
  lua_State *L = lua_newstate(fault_alloc, &s->fault, 91);
  assert(L && !lua_gc(L, LUA_GCSTOP));
  lua_createtable(L, 192, 0);  /* old strings, when retained */
  lua_createtable(L, 0, 4);    /* destination needs no table growth */
  if (gen) {
    lua_gc(L, LUA_GCPARAM, LUA_GCPMINORMAJOR, 0);
    assert(lua_gc(L, LUA_GCGEN) == LUA_GCINC);
  } else assert(!lua_gc(L, LUA_GCCOLLECT));
  return L;
}

static int fill(lua_State *L, State *s, int limit, int keep) {
  for (int i = 0; i < limit; ++i) {
    char key[32];
    int len = snprintf(key, sizeof key, "bucket-%03d", i);
    size_t before = s->fault.ledger.allocations;
    lua_pushlstring(L, key, len);
    size_t count = s->fault.ledger.allocations - before;
    if (count > 1) {
      assert(count == 2);
      return i;
    }
    assert(count == 1);
    if (keep) lua_rawseti(L, 1, i + 1);
    else lua_pop(L, 1);
  }
  return limit;
}

static int find_limit(int gen) {
  State s = {0};
  lua_State *L = start(&s, gen);
  int limit = fill(L, &s, 192, 1);
  assert(limit > 1 && limit < 192);
  lua_close(L);
  assert(!s.fault.ledger.live && !s.fault.ledger.bytes);
  return limit;
}

static int operation(lua_State *L) {
  void *ud;
  assert(lua_getallocf(L, &ud) == fault_alloc);
  State *s = ud;
  if (s->op == EXTERNAL) lua_pushexternalstring(L, text, sizeof text - 1, NULL, NULL);
  if (s->op == INVALID) lua_pushnil(L);
  if (s->op >= FIELD) lua_pushinteger(L, 128);
  arm(L, &s->fault, s->at, s->budget);
  switch (s->op) {
    case BYTES: lua_pushlstring(L, text, sizeof text - 1); break;
    case CSTRING: lua_pushstring(L, text); break;
    case LOOKUP: lua_getfield(L, 1, text); break;
    case FIELD: lua_setfield(L, 1, text); break;
    case EXTERNAL: case INVALID: lua_rawset(L, 1); break;
    default: abort();
  }
  s->fault.active = 0;
  return s->op < FIELD;
}

static int trial(Op op, int gen, int limit, int keep, size_t at, int budget, int dump) {
  State s = {.op = op, .at = at, .budget = budget};
  lua_State *L = start(&s, gen);
  assert(fill(L, &s, limit, keep) == limit);
  lua_pushcfunction(L, operation);
  lua_pushvalue(L, 2);
  int rc = lua_pcall(L, 1, op < FIELD, 0);
  s.fault.active = 0;
  const Request *r = &s.fault.req;
  int expected = (at == 2 && budget == 2) ? LUA_ERRMEM :
                 (op == INVALID ? LUA_ERRRUN : LUA_OK);
  int ok = rc == expected && (budget ? observed_retry(&s.fault) : r->requests == 2);
  if (rc == LUA_OK) {
    if (op == LOOKUP) assert(lua_isnil(L, -1));
    else if (op < FIELD) assert(!strcmp(lua_tostring(L, -1), text));
    else {
      lua_getfield(L, 2, text);
      assert(lua_tointeger(L, -1) == 128);
    }
  } else {
    const char *msg = rc == LUA_ERRMEM ? "not enough memory" : "table index is nil";
    assert(!strcmp(lua_tostring(L, -1), msg));
    lua_pushnil(L); assert(!lua_next(L, 2));
  }
  size_t before = s.fault.ledger.allocations;
  lua_pushliteral(L, "different-follow-up-key");
  size_t next = s.fault.ledger.allocations - before;
  ok &= next == (size_t)(1 + (keep && at == 1 && budget == 2));
  assert(!lua_gc(L, LUA_GCISRUNNING));
  lua_close(L);
  assert(!s.fault.ledger.live && !s.fault.ledger.bytes && s.fault.discarded == 1);
  if (dump || !ok)
    printf("%s %s keep=%d #%zu/%d rc=%d denied=%d retry=%d changed=%d next=%zu %s\n",
           gen ? "gen" : "inc", names[op], keep, at, budget, rc, r->denied,
           r->retries, r->different, next, ok ? "ok" : "mismatch");
  return !ok;
}

int main(int argc, char **argv) {
  int failed = 0, total = 0, dump = argc > 1 && !strcmp(argv[1], "--dump");
  for (int gen = 0; gen <= 1; ++gen) {
    int limit = find_limit(gen);
    if (dump) printf("threshold=%d\n", limit);
    for (Op op = BYTES; op < END; ++op)
      for (int keep = 0; keep <= 1; ++keep)
        for (int fault = 0; fault <= 4; ++fault) {
          size_t at = (fault + 1) / 2;
          int budget = fault ? 2 - fault % 2 : 0;
          failed += trial(op, gen, limit, keep, at, budget, dump);
          ++total;
        }
  }
  printf("interning: %d trials, %d differences\n", total, failed);
  return failed != 0;
}
