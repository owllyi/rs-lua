/* Compare emergency GC with Lua 5.5.1. Each trial uses a fresh, bounded
 * state. Fail only the selected allocation, optionally also its exact
 * retry. The allocator and external owner never call a Lua API. */
#include "alloc.h"
#include "lauxlib.h"
#include <stdint.h>
#include <stdio.h>

typedef enum {
  SHORT, LONG, TABLE, UDATA, STACK, CLOSURE, THREAD,
  TEXT, BINARY, SYNTAX, TRUNCATED, MODE, READER
} Op;
typedef struct {
  Op op;
  const char *name;
  int at, normal;
} Case;
static const Case cases[] = {
  {SHORT, "short", 1, LUA_OK}, {LONG, "long", 1, LUA_OK},
  {TABLE, "table", 1, LUA_OK}, {TABLE, "table", 2, LUA_OK},
  {TABLE, "table", 3, LUA_OK}, {UDATA, "userdata", 1, LUA_OK},
  {STACK, "checkstack", 1, LUA_OK}, {CLOSURE, "closure", 1, LUA_OK},
  {THREAD, "thread", 1, LUA_OK}, {THREAD, "thread", 2, LUA_OK},
  {TEXT, "text", 1, LUA_OK}, {TEXT, "text", 2, LUA_OK},
  {BINARY, "binary", 1, LUA_OK}, {BINARY, "binary", 2, LUA_OK},
  {SYNTAX, "syntax", 1, LUA_ERRSYNTAX},
  {TRUNCATED, "truncated", 1, LUA_ERRSYNTAX},
  {MODE, "mode", 1, LUA_ERRSYNTAX}, {READER, "reader", 0, LUA_ERRRUN},
};
static const char token[] = "a uniquely owned unreachable external string for emergency collection";
static const char shortstr[] = "unique-short-string-327";
static const char longstr[613] = "long\0allocation";
static const char text[] = "return 321";
static struct { char bytes[512]; size_t n; } binary;

typedef struct {
  Ledger ledger;
  const Case *test;
  int armed, budget, grows, denied, retries, waiting, other;
  uintptr_t ptr;
  size_t old, size;
  int swept, finalized, swept_at_retry, finalized_at_retry;
  int load_status, reads;
} Trial;

static void *allocate(void *ud, void *ptr, size_t old, size_t size) {
  Trial *t = ud;
  if (t->armed && size && (!ptr || size > old)) {
    ++t->grows;
    if (t->grows == t->test->at) {
      t->ptr = (uintptr_t)ptr;
      t->old = old;
      t->size = size;
      t->waiting = 1;
      ++t->denied;
      return NULL;
    }
    if (t->waiting) {
      t->waiting = 0;
      if (t->ptr == (uintptr_t)ptr && t->old == old && t->size == size) {
        ++t->retries;
        t->swept_at_retry = t->swept;
        t->finalized_at_retry = t->finalized;
        if (t->denied < t->budget) {
          ++t->denied;
          t->waiting = 1;
          return NULL;
        }
      } else {
        t->other = 1;  /* A different request is not a retry. */
      }
    }
  }
  return tracked_alloc(&t->ledger, ptr, old, size);
}

static void *release(void *ud, void *p, size_t old, size_t size) {
  Trial *t = ud;
  assert(p == token && old == sizeof token && size == 0);
  assert(++t->swept == 1);
  return NULL;
}

static Trial *trial(lua_State *L) {
  void *ud = NULL;
  assert(lua_getallocf(L, &ud) == allocate);
  return ud;
}

static int finalize(lua_State *L) {
  assert(lua_type(L, 1) == LUA_TUSERDATA && *(unsigned char *)lua_touserdata(L, 1) == 173);
  assert(++trial(L)->finalized == 1);
  return 0;
}

/* Keep every object live through a full cycle or mode switch, then remove
 * three strong roots. A minor-only collection cannot release the old token. */
static void garbage(lua_State *L, int mode) {
  assert(lua_gc(L, LUA_GCSTOP) == 0);
  lua_pushinteger(L, 71);                /* 1 sentinel */
  lua_createtable(L, 3, 0);              /* 2 weak values */
  lua_newtable(L);
  lua_pushliteral(L, "v");
  lua_setfield(L, -2, "__mode");
  lua_setmetatable(L, 2);
  lua_newtable(L);                       /* 3 strongly reachable */
  lua_newtable(L);                       /* 4 weak only after settop */
  *(unsigned char *)lua_newuserdatauv(L, 1, 0) = 173; /* 5 pending __gc */
  lua_newtable(L);
  lua_pushcfunction(L, finalize);
  lua_setfield(L, -2, "__gc");
  lua_setmetatable(L, 5);
  lua_pushvalue(L, 4); lua_rawseti(L, 2, 1);
  lua_pushvalue(L, 5); lua_rawseti(L, 2, 2);
  lua_pushvalue(L, 3); lua_rawseti(L, 2, 3);
  lua_pushexternalstring(L, token, sizeof token - 1, release, trial(L));
  if (mode == LUA_GCGEN) assert(lua_gc(L, mode) == LUA_GCINC);
  else assert(lua_gc(L, LUA_GCCOLLECT) == 0);
  lua_settop(L, 3);
  assert(!trial(L)->swept && !trial(L)->finalized);
}

static int cleared(lua_State *L) {
  assert(lua_gettop(L) == 3 && lua_tointeger(L, 1) == 71);
  int plain = lua_rawgeti(L, 2, 1);
  int pending = lua_rawgeti(L, 2, 2);
  assert((plain == LUA_TNIL || plain == LUA_TTABLE) &&
         (pending == LUA_TNIL || pending == LUA_TUSERDATA));
  assert(lua_rawgeti(L, 2, 3) == LUA_TTABLE && lua_rawequal(L, -1, 3));
  lua_pop(L, 3);
  return (plain == LUA_TNIL) + 2 * (pending == LUA_TNIL);
}

static int writer(lua_State *L, const void *p, size_t n, void *ud) {
  (void)L; (void)ud;
  assert(n <= sizeof binary.bytes - binary.n);
  if (n) memcpy(binary.bytes + binary.n, p, n);
  binary.n += n;
  return 0;
}

static const char *reader(lua_State *L, void *ud, size_t *len) {
  Trial *t = ud;
  if (t->reads++) { *len = 0; return NULL; }
  switch (t->test->op) {
    case READER: lua_pushinteger(L, 814); lua_error(L); abort();
    case SYNTAX: *len = 8; return "return )";
    case TRUNCATED: *len = 4; return binary.bytes;
    case BINARY: *len = binary.n; return binary.bytes;
    default: *len = sizeof text - 1; return text;
  }
}

static int captured(lua_State *L) {
  lua_pushvalue(L, lua_upvalueindex(1));
  lua_pushvalue(L, lua_upvalueindex(2));
  return 2;
}

/* Arm inside the protected C function, after the call frame is established.
 * For lua_load, record its own status separately from the outer pcall. */
static int operate(lua_State *L) {
  Trial *t = trial(L);
  Op op = t->test->op;
  t->armed = t->budget != 0;
  switch (op) {
    case SHORT: lua_pushlstring(L, shortstr, sizeof shortstr - 1); break;
    case LONG: lua_pushlstring(L, longstr, sizeof longstr); break;
    case TABLE: lua_createtable(L, 7, 5); break;
    case UDATA: memset(lua_newuserdatauv(L, 47, 2), 83, 47); break;
    case STACK: lua_pushboolean(L, lua_checkstack(L, 4096)); break;
    case CLOSURE:
      lua_pushvalue(L, 1); lua_pushinteger(L, 109);
      lua_pushcclosure(L, captured, 2); break;
    case THREAD: assert(lua_newthread(L)); break;
    default:
      t->load_status = lua_load(L, reader, t, "=memory", op == MODE ? "b" : NULL);
      break;
  }
  t->armed = 0;
  return 1;
}

static int invoke(lua_State *L, Trial *t, int *stack_ok) {
  Op op = t->test->op;
  t->load_status = t->reads = 0;
  lua_pushcfunction(L, operate);
  lua_pushvalue(L, 3);
  int outer = lua_pcall(L, 1, 1, 0);
  t->armed = 0;
  assert(lua_gettop(L) == 4 && (op < TEXT || outer == LUA_OK));
  int rc = outer == LUA_OK ? t->load_status : outer;
  *stack_ok = -1;
  if (rc == LUA_ERRMEM) {
    assert(lua_type(L, 4) == LUA_TSTRING && !strcmp(lua_tostring(L, 4), "not enough memory"));
  } else if (rc == LUA_ERRSYNTAX) {
    assert(lua_type(L, 4) == LUA_TSTRING && strstr(lua_tostring(L, 4),
      op == TRUNCATED ? "bad binary format (truncated chunk)" :
      op == MODE ? "attempt to load a text chunk" : "near ')'"));
  } else if (rc == LUA_ERRRUN) {
    assert(op == READER && lua_tointeger(L, 4) == 814);
  } else {
    assert(rc == LUA_OK);
    switch (op) {
      case SHORT: assert(!strcmp(lua_tostring(L, 4), shortstr)); break;
      case LONG: assert(lua_rawlen(L, 4) == sizeof longstr &&
                        !memcmp(lua_tostring(L, 4), longstr, sizeof longstr)); break;
      case TABLE:
        assert(lua_istable(L, 4));
        lua_pushinteger(L, 82); lua_rawseti(L, 4, 7);
        lua_pushinteger(L, 37); lua_rawsetp(L, 4, t);
        lua_rawgeti(L, 4, 7); lua_rawgetp(L, 4, t);
        assert(lua_tointeger(L, -2) == 82 && lua_tointeger(L, -1) == 37);
        break;
      case UDATA:
        assert(lua_rawlen(L, 4) == 47 && ((unsigned char *)lua_touserdata(L, 4))[46] == 83);
        assert(lua_getiuservalue(L, 4, 2) == LUA_TNIL);
        break;
      case STACK: assert(lua_isboolean(L, 4)); *stack_ok = lua_toboolean(L, 4); break;
      case CLOSURE:
        assert(lua_pcall(L, 0, 2, 0) == LUA_OK && lua_rawequal(L, 3, 4));
        assert(lua_tointeger(L, 5) == 109);
        break;
      case THREAD: {
        lua_State *T = lua_tothread(L, 4);
        assert(T && !lua_gettop(T));
        lua_pushinteger(T, 58); lua_xmove(T, L, 1);
        assert(lua_tointeger(L, 5) == 58);
        break;
      }
      default:
        assert(op == TEXT || op == BINARY);
        assert(lua_pcall(L, 0, 1, 0) == LUA_OK && lua_tointeger(L, 4) == 321);
        break;
    }
  }
  lua_settop(L, 3);
  return rc;
}

static int check(const Case *test, int mode, int budget, int dump) {
  Trial t = {.test = test, .budget = budget, .swept_at_retry = -1};
  lua_State *L = lua_newstate(allocate, &t, 17);
  assert(L);
  garbage(L, mode);
  assert(!cleared(L));
  int stack_ok;
  int rc = invoke(L, &t, &stack_ok);
  int weak = cleared(L), running = lua_gc(L, LUA_GCISRUNNING);
  /* luaD_reallocstack disables emergency GC while pointers are relative. */
  int stack = test->op == STACK, emergency = budget && !stack;
  int ok = rc == (emergency && budget == 2 ? LUA_ERRMEM : test->normal)
    && stack_ok == (stack ? !budget : -1)
    && t.denied == (stack && budget ? 1 : budget)
    && t.retries == emergency && t.swept_at_retry == (emergency ? 1 : -1)
    && !t.finalized_at_retry && weak == 3 * emergency && t.swept == emergency
    && !t.finalized && !running && !t.other;
  int drop = t.swept, final = t.finalized;

  /* The same state must recover after either an error or a false return. */
  t.budget = 0;
  int next_stack;
  assert(invoke(L, &t, &next_stack) == test->normal && (!stack || next_stack));
  lua_pushlstring(L, longstr, sizeof longstr); lua_pop(L, 1);
  for (int i = 0; i < 2; ++i) {
    assert(!lua_gc(L, LUA_GCCOLLECT) && !lua_gc(L, LUA_GCISRUNNING));
    if (cleared(L) != 3 || t.swept != 1 || t.finalized != 1) ok = 0;
  }
  assert(lua_gc(L, mode) == mode);
  assert(!lua_gc(L, LUA_GCRESTART) && lua_gc(L, LUA_GCISRUNNING));
  lua_close(L);
  assert(!t.ledger.live && !t.ledger.bytes);
  if (t.swept != 1 || t.finalized != 1) ok = 0;
  if (dump || !ok) {
    printf("%s %s/%d fail=%d rc=%d stack=%d denied=%d retry=%d other=%d before=%d weak=%d drop=%d final=%d running=%d closed=%d %s\n",
           mode == LUA_GCGEN ? "gen" : "inc", test->name, test->at, budget, rc,
           stack_ok, t.denied, t.retries, t.other, t.swept_at_retry, weak, drop, final, running, t.finalized,
           ok ? "ok" : "DIFF");
    fflush(stdout);
  }

  return !ok;
}

int main(int argc, char **argv) {
  int dump = argc > 1 && !strcmp(argv[1], "--dump");
  for (int at = 1; at <= 2; ++at) {
    Case bootstrap = {SHORT, "bootstrap", at, 0};
    Trial t = {.test = &bootstrap, .armed = 1, .budget = 1};
    assert(!lua_newstate(allocate, &t, 17));
    assert(t.denied == 1 && !t.retries && !t.ledger.live && !t.ledger.bytes);
  }
  lua_State *L = luaL_newstate();
  assert(L && luaL_loadbufferx(L, text, sizeof text - 1, "=memory", "t") == LUA_OK);
  assert(!lua_dump(L, writer, NULL, 0) && binary.n > 4);
  lua_close(L);
  int failures = 0, total = 0;
  for (int i = 0; i < 2; ++i)
    for (size_t c = 0; c < sizeof cases / sizeof cases[0]; ++c)
      for (int budget = 0; budget <= (cases[c].at ? 2 : 0); ++budget) {
        failures += check(&cases[c], i ? LUA_GCGEN : LUA_GCINC, budget, dump);
        ++total;
      }
  printf("emergency: %d trials, %d differences, bootstrap, API recovery and allocator balance checked\n", total, failures);
  return failures ? EXIT_FAILURE : EXIT_SUCCESS;
}
