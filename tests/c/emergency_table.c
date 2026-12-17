/* Exhaust the distinct positive allocations for each host-side table write.
 * The C and Rust tables need not grow at the same density or in the same
 * number of requests. Record and fault each implementation's own sequence. */
#include "emergency_track.h"
#include "lauxlib.h"
#include <stdio.h>
#include <math.h>

typedef enum {
  RAW, RAW_I, RAW_P, SET, SET_I, FIELD, GLOBAL, HASH, MIXED, WEAK_HASH,
  WEAK_ARRAY, WEAK_KEY, CHAIN, CHAIN_FIELD, CALLBACK, CALL_FIELD, THROW, REPLACE,
  RAW_NIL, RAW_NAN, SET_NIL, SET_NAN, END
} Op;
static const char *const names[END] = {
  "raw", "rawi", "rawp", "set", "seti", "field", "global", "hash", "mixed",
  "weak-hash", "weak-array", "weak-key", "chain", "chain-field", "callback",
  "callback-field", "throw", "replace", "raw nil", "raw NaN", "set nil", "set NaN"
};
static const char field[] = "the field name is a fresh string not on the caller's stack";
static const char marker[] = "retained by one userdata and its only uservalue";
static char keys[32];

typedef struct {
  uintptr_t address;
  int released;
} Owner;
typedef struct {
  Fault fault;
  Op op;
  size_t at;
  int budget, filled, calls, completed, attempt, direct;
  Owner owners[2][2];
} State;

static State *state(lua_State *L) {
  void *ud;
  assert(lua_getallocf(L, &ud) == fault_alloc);
  return ud;
}

static void *release(void *ud, void *p, size_t old, size_t size) {
  Owner *owner = ud;
  assert(!size && old == sizeof marker && p == marker);
  assert(!owner->released);
  ++owner->released;
  return NULL;
}

static void push_object(lua_State *L, State *s, int kind) {
  Owner *owner = &s->owners[s->attempt][kind];
  void *p = lua_newuserdatauv(L, 23, 1);
  assert(!owner->address && !owner->released);
  owner->address = (uintptr_t)p;
  memset(p, 117 + kind, 23);
  lua_pushexternalstring(L, marker, sizeof marker - 1, release, owner);
  assert(lua_setiuservalue(L, -2, 1));
}

static void check_object(lua_State *L, State *s, int kind, int index) {
  Owner *owner = &s->owners[s->attempt][kind];
  assert(owner->address && !owner->released);
  assert(lua_type(L, index) == LUA_TUSERDATA && lua_rawlen(L, index) == 23);
  unsigned char *p = lua_touserdata(L, index);
  assert((uintptr_t)p == owner->address && p[22] == 117 + kind);
  assert(lua_getiuservalue(L, index, 1) == LUA_TSTRING);
  assert(lua_tostring(L, -1) == marker);
  lua_pop(L, 1);
}

static int prepare_call(lua_State *L) {
  assert(!lua_gettop(L));
  return 0;
}

static int callback(lua_State *L) {
  State *s = state(L);
  ++s->calls;
  assert(lua_gettop(L) == 3);
  if (s->op == CALL_FIELD) {
    assert(s->fault.active && !strcmp(lua_tostring(L, 2), field));
  } else {
    assert((s->op == CALLBACK || s->op == THROW) && !s->fault.active);
    assert(lua_checkstack(L, 1024));
    check_object(L, s, 0, 2);
  }
  check_object(L, s, 1, 3);
  lua_pushvalue(L, 2);
  lua_pushvalue(L, 3);
  if (s->op != CALL_FIELD) arm(L, &s->fault, s->at, s->budget);
  lua_rawset(L, 1);  /* retry the nested allocation, never the callback */
  s->fault.active = 0;
  ++s->completed;
  assert(lua_gettop(L) == 3);
  if (s->op == THROW) {
    lua_pushinteger(L, 817);
    return lua_error(L);
  }
  return 0;
}

static int dense(Op op) {
  return op == RAW_I || op == SET_I || op == MIXED || op == WEAK_ARRAY;
}

/* Find a nonempty hash resize so the weak version has entries that will
 * vanish during the retry. Do this on a separate, otherwise identical map. */
static int hash_limit(lua_State *L, State *s) {
  lua_newtable(L);
  for (int i = 0; i < 24; ++i) {
    size_t before = s->fault.ledger.allocations;
    lua_pushinteger(L, 42);
    lua_rawsetp(L, -2, &keys[i]);
    if (i >= 2 && s->fault.ledger.allocations > before) {
      lua_pop(L, 1);
      return i;
    }
  }
  abort();
}

static void setup(lua_State *L, State *s, int mode) {
  Op op = s->op;
  assert(!lua_gc(L, LUA_GCSTOP));
  lua_pushinteger(L, 71);
  if (op == GLOBAL) lua_pushglobaltable(L);
  else lua_createtable(L, dense(op) ? 4 : 0, op == MIXED ? 2 : 0);
  if (op == WEAK_HASH || op == WEAK_ARRAY || op == WEAK_KEY) {
    lua_newtable(L);
    lua_pushstring(L, op == WEAK_KEY ? "k" : "v");
    lua_setfield(L, -2, "__mode");
    lua_setmetatable(L, 2);
  } else if (op == CHAIN || op == CHAIN_FIELD) {
    lua_newtable(L);  /* weak metatable: only root of the destination */
    lua_newtable(L);
    lua_pushliteral(L, "v");
    lua_setfield(L, -2, "__mode");
    lua_setmetatable(L, -2);
    lua_setmetatable(L, 2);
  } else if (op == RAW || op == CALLBACK || op == CALL_FIELD || op == THROW || op == REPLACE) {
    lua_newtable(L);
    lua_pushcfunction(L, callback);
    lua_setfield(L, -2, "__newindex");
    lua_setmetatable(L, 2);
  }
  if (mode == LUA_GCGEN) {
    lua_gc(L, LUA_GCPARAM, LUA_GCPMINORMAJOR, 0);
    assert(lua_gc(L, mode) == LUA_GCINC);
  } else assert(!lua_gc(L, LUA_GCCOLLECT));
  if (op == CHAIN || op == CHAIN_FIELD) {
    assert(lua_getmetatable(L, 2));
    lua_newtable(L);
    lua_setfield(L, -2, "__newindex");
    lua_pop(L, 1);
  }
  if (dense(op)) {
    for (int i = 1; i <= 4; ++i) {
      if (op == WEAK_ARRAY) lua_newtable(L);
      else lua_pushinteger(L, 200 + i);
      lua_rawseti(L, 2, i);
    }
    if (op == MIXED) {
      lua_pushinteger(L, 599); lua_rawseti(L, 2, 9);
      lua_pushinteger(L, 600); lua_rawsetp(L, 2, keys);
    }
  } else if (op == HASH || op == WEAK_HASH) {
    s->filled = hash_limit(L, s);
    for (int i = 0; i < s->filled; ++i) {
      if (op == WEAK_HASH) lua_newtable(L);
      else lua_pushinteger(L, 300 + i);
      lua_rawsetp(L, 2, &keys[i]);
    }
  } else if (op == REPLACE) {
    lua_pushinteger(L, 501);
    lua_rawseti(L, 2, 5);
  }
  assert(lua_gettop(L) == 2);
}

static int write_table(lua_State *L) {
  State *s = state(L);
  int reentrant = s->op == CALLBACK || s->op == THROW;
  switch (s->op) {
    case RAW: case SET: case WEAK_KEY: case CHAIN: case CALLBACK: case THROW:
      push_object(L, s, 0);
      break;
    default: break;
  }
  push_object(L, s, 1);
  if (s->op == CALL_FIELD) {
    /* Let callback entry reuse an existing call frame and stack. Faults
     * cover a field name before callback entry and growth inside it. */
    assert(lua_checkstack(L, 1024));
    lua_pushcfunction(L, prepare_call);
    lua_call(L, 0, 0);
  }
  if (!reentrant) arm(L, &s->fault, s->at, s->budget);
  switch (s->op) {
    case RAW: lua_rawset(L, -3); break;
    case RAW_I: case MIXED: case WEAK_ARRAY: lua_rawseti(L, -2, 5); break;
    case RAW_P: case HASH: case WEAK_HASH: lua_rawsetp(L, -2, &keys[s->filled]); break;
    case SET: case WEAK_KEY: case CHAIN: case CALLBACK: case THROW:
      lua_settable(L, -3);
      break;
    case SET_I: case REPLACE: lua_seti(L, -2, 5); break;
    case FIELD: case CHAIN_FIELD: case CALL_FIELD: lua_setfield(L, -2, field); break;
    case GLOBAL: lua_setglobal(L, field); break;
    default: abort();
  }
  s->fault.active = 0;
  assert(lua_gettop(L) == 1 && lua_istable(L, 1));
  return 0;
}

static void check_old(lua_State *L, State *s, int swept) {
  if (dense(s->op)) {
    for (int i = 1; i <= 4; ++i) {
      int type = lua_rawgeti(L, 2, i);
      if (s->op == WEAK_ARRAY) assert(type == (swept ? LUA_TNIL : LUA_TTABLE));
      else assert(lua_tointeger(L, -1) == 200 + i);
      lua_pop(L, 1);
    }
    if (s->op == MIXED) {
      lua_rawgeti(L, 2, 9); assert(lua_tointeger(L, -1) == 599); lua_pop(L, 1);
      lua_rawgetp(L, 2, keys); assert(lua_tointeger(L, -1) == 600); lua_pop(L, 1);
    }
  }
  for (int i = 0; i < s->filled; ++i) {
    int type = lua_rawgetp(L, 2, &keys[i]);
    if (s->op == WEAK_HASH) assert(type == (swept ? LUA_TNIL : LUA_TTABLE));
    else assert(lua_tointeger(L, -1) == 300 + i);
    lua_pop(L, 1);
  }
}

static void check_write(lua_State *L, State *s, int present, int full) {
  int table = 2;
  assert(lua_gettop(L) == 2 && lua_tointeger(L, 1) == 71);
  if (s->op == CHAIN || s->op == CHAIN_FIELD) {
    if (!s->direct) {
      lua_pushnil(L); assert(!lua_next(L, 2));
    }
    assert(lua_getmetatable(L, 2));
    int type = lua_getfield(L, -1, "__newindex");
    if (full || s->direct) {
      assert(type == LUA_TNIL);
      lua_pop(L, 2);
      if (!s->direct) return;
    } else {
      assert(type == LUA_TTABLE);
      table = 4;
    }
  }
  switch (s->op) {
    case RAW: case SET: case WEAK_KEY: case CHAIN: case CALLBACK: case THROW:
      lua_pushnil(L);
      assert(!!lua_next(L, table) == present);
      if (present) {
        check_object(L, s, 0, -2);
        check_object(L, s, 1, -1);
        lua_pop(L, 1);
        assert(!lua_next(L, table));
      }
      lua_settop(L, 2);
      return;
    case RAW_P: case HASH: case WEAK_HASH: lua_rawgetp(L, 2, &keys[s->filled]); break;
    case FIELD: case CHAIN_FIELD: case CALL_FIELD: lua_getfield(L, table, field); break;
    case GLOBAL: lua_getglobal(L, field); break;
    default: lua_rawgeti(L, 2, 5); break;
  }
  if (present) check_object(L, s, 1, -1);
  else assert(lua_isnil(L, -1));
  lua_settop(L, 2);
}

static void invoke(lua_State *L, State *s) {
  int before = s->calls;
  lua_pushcfunction(L, write_table);
  lua_pushvalue(L, 2);
  int rc = lua_pcall(L, 1, 0, 0);
  s->fault.active = 0;
  if (s->budget) assert(observed_retry(&s->fault));
  if (s->budget == 2) {
    assert(rc == LUA_ERRMEM && !strcmp(lua_tostring(L, -1), "not enough memory"));
    lua_pop(L, 1);
  } else if (s->op == THROW) {
    assert(rc == LUA_ERRRUN && lua_tointeger(L, -1) == 817);
    lua_pop(L, 1);
  } else assert(rc == LUA_OK);
  int entered = s->op == CALLBACK || s->op == THROW ||
                (s->op == CALL_FIELD && !(s->at == 1 && s->budget == 2));
  assert(s->calls == before + entered && s->completed == (entered && s->budget != 2));
  /* On a field-name fault the weak target disappears before lookup.
   * During table growth the target has been selected and must survive. */
  if (s->op == CHAIN_FIELD && s->at == 1 && s->budget) s->direct = 1;
  assert(!lua_gc(L, LUA_GCISRUNNING));
  check_old(L, s, s->budget || s->attempt);
  check_write(L, s, s->budget != 2, 0);
}

static size_t trial(Op op, int mode, size_t at, int budget) {
  State s = {.op = op, .at = at, .budget = budget};
  lua_State *L = lua_newstate(fault_alloc, &s.fault, 91);
  assert(L);
  setup(L, &s, mode);
  invoke(L, &s);
  size_t count = s.fault.req.requests;
  if (budget == 2) {
    s.at = s.budget = 0;
    s.attempt = 1;
    invoke(L, &s);  /* the same receiver and Lua state remain usable */
  }
  int strong = op != WEAK_ARRAY && op != WEAK_HASH && op != WEAK_KEY &&
               op != CHAIN && (op != CHAIN_FIELD || s.direct);
  if (mode == LUA_GCGEN && strong) {
    for (int i = 0; i < 3; ++i) {
      assert(!lua_gc(L, LUA_GCSTEP, (size_t)0));
      check_write(L, &s, 1, 0);
    }
  }
  assert(!lua_gc(L, LUA_GCCOLLECT) && !lua_gc(L, LUA_GCISRUNNING));
  check_old(L, &s, 1);
  check_write(L, &s, strong, 1);
  if (!strong) assert(s.owners[s.attempt][1].released);
  lua_close(L);
  for (int a = 0; a <= s.attempt; ++a)
    for (int k = 0; k <= 1; ++k)
      assert(s.owners[a][k].released == !!s.owners[a][k].address);
  assert(s.fault.discarded == s.attempt + 1);
  assert(!s.fault.ledger.bytes && !s.fault.ledger.live);
  return count;
}

static int invalid(lua_State *L) {
  State *s = state(L);
  if (s->op == RAW_NAN || s->op == SET_NAN) lua_pushnumber(L, NAN);
  else lua_pushnil(L);
  lua_pushinteger(L, 543);
  arm(L, &s->fault, s->at, s->budget);
  if (s->op == RAW_NIL || s->op == RAW_NAN) lua_rawset(L, 1);
  else lua_settable(L, 1);
  abort();
}

static size_t invalid_trial(Op op, int mode, size_t at, int budget) {
  State s = {.op = op, .at = at, .budget = budget};
  lua_State *L = lua_newstate(fault_alloc, &s.fault, 91);
  assert(L);
  setup(L, &s, mode);
  lua_pushcfunction(L, invalid);
  lua_pushvalue(L, 2);
  int rc = lua_pcall(L, 1, 0, 0);
  s.fault.active = 0;
  assert(lua_gettop(L) == 3 && !lua_gc(L, LUA_GCISRUNNING));
  if (budget) assert(observed_retry(&s.fault));
  if (budget == 2) {
    assert(rc == LUA_ERRMEM && !strcmp(lua_tostring(L, -1), "not enough memory"));
  } else {
    int nan = op == RAW_NAN || op == SET_NAN;
    const char *msg = nan ? "table index is NaN" : "table index is nil";
    assert(rc == LUA_ERRRUN && !strcmp(lua_tostring(L, -1), msg));
  }
  lua_pop(L, 1);
  lua_pushnil(L); assert(!lua_next(L, 2));
  lua_pushinteger(L, 42); lua_rawseti(L, 2, 1);
  lua_rawgeti(L, 2, 1); assert(lua_tointeger(L, -1) == 42);
  lua_close(L);
  assert(s.fault.discarded == 1 && !s.fault.ledger.bytes && !s.fault.ledger.live);
  return s.fault.req.requests;
}

int main(int argc, char **argv) {
  int dump = argc > 1 && !strcmp(argv[1], "--dump");
  int total = 0;
  if (dump) setvbuf(stdout, NULL, _IONBF, 0);
  for (int gen = 0; gen <= 1; ++gen) {
    int mode = gen ? LUA_GCGEN : LUA_GCINC;
    for (Op op = RAW; op < END; ++op) {
      if (dump) printf("%s %s", gen ? "gen" : "inc", names[op]);
      size_t (*run)(Op, int, size_t, int) = op >= RAW_NIL ? invalid_trial : trial;
      size_t count = run(op, mode, 0, 0);
      assert((op == REPLACE ? count == 0 : count > 0) && count < 16);
      ++total;
      for (size_t at = 1; at <= count; ++at) {
        for (int budget = 1; budget <= 2; ++budget) {
          if (dump) printf(" #%zu/%d", at, budget);
          run(op, mode, at, budget);
          ++total;
        }
      }
      if (dump) puts(" ok");
    }
  }
  printf("table writes: %d trials passed\n", total);
}
